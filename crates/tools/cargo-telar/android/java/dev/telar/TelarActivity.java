package dev.telar;

import android.Manifest;
import android.app.NativeActivity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.Uri;
import android.os.Build;
import android.provider.OpenableColumns;
import android.util.Log;
import android.view.View;
import android.view.Window;
import android.view.WindowInsetsController;
import android.webkit.MimeTypeMap;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;
import java.io.ByteArrayOutputStream;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.Locale;

/**
 * The activity a Telar app runs in: a native activity that also hands the native code what a plain native activity never hears: what the system document picker answers, what becomes of the network, what the system keeps of the window, back, and the links opened into it while it runs.
 */
public class TelarActivity extends NativeActivity {
    private static final String TAG = "telar";
    private static final String[] NONE = new String[0];

    /** What follows the network now, or null while nothing does. */
    private static ConnectivityManager.NetworkCallback networkCallback;

    /** What answers back in the app, or null until it first does and on a system that sends back as a key. */
    private BackAnswer backAnswer;

    /**
     * Whether back is the app's to answer, through {@link #pressedBack}; the system leaves the app otherwise. Callable from any thread. A system that still sends back as a key ignores it, and the native code hears the key.
     */
    public void handleBack(boolean isHandled) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
            return;
        }
        runOnUiThread(() -> {
            if (backAnswer == null) {
                backAnswer = new BackAnswer(this);
            }
            backAnswer.answer(isHandled);
        });
    }

    /** The one class to name the types Android 13 brought, so an earlier version, which never loads it, loads the activity. */
    private static final class BackAnswer {
        private final OnBackInvokedDispatcher dispatcher;
        private final OnBackInvokedCallback callback = TelarActivity::pressedBack;
        private boolean isRegistered;

        BackAnswer(TelarActivity activity) {
            dispatcher = activity.getOnBackInvokedDispatcher();
        }

        void answer(boolean isHandled) {
            if (isHandled == isRegistered) {
                return;
            }
            if (isHandled) {
                dispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, callback);
            } else {
                dispatcher.unregisterOnBackInvokedCallback(callback);
            }
            isRegistered = isHandled;
        }
    }

    /** The person went back while the app answers it. Registered by the native code. */
    private static native void pressedBack();

    /**
     * Draws the clock, the icons and the buttons of the system's bars dark, over an app whose ground {@code isLight}, and light otherwise. Callable from any thread.
     */
    public void drawBarsOver(boolean isLight) {
        runOnUiThread(() -> {
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
                drawBarsByFlags(isLight);
            } else {
                BarAppearance.draw(getWindow(), isLight);
            }
        });
    }

    @SuppressWarnings("deprecation")
    private void drawBarsByFlags(boolean isLight) {
        View decor = getWindow().getDecorView();
        int dark = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
        int others = decor.getSystemUiVisibility() & ~dark;
        decor.setSystemUiVisibility(isLight ? others | dark : others);
    }

    /** The one class to name the types Android 11 brought, so an earlier version, which never loads it, loads the activity. */
    private static final class BarAppearance {
        private static final int DARK =
                WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;

        static void draw(Window window, boolean isLight) {
            window.getInsetsController().setSystemBarsAppearance(isLight ? DARK : 0, DARK);
        }
    }

    /**
     * Tells the native code, through {@link #insetsChanged}, each time the system keeps another part of the window for itself: its bars, a cutout, the soft keyboard. Callable from any thread.
     */
    public void watchInsets() {
        runOnUiThread(() -> getWindow().getDecorView().setOnApplyWindowInsetsListener((view, insets) -> {
            insetsChanged();
            return view.onApplyWindowInsets(insets);
        }));
    }

    /** What the system keeps of the window may have moved. Registered by the native code. */
    private static native void insetsChanged();

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        String uri = intent.getDataString();
        if (!Intent.ACTION_VIEW.equals(intent.getAction()) || uri == null) {
            return;
        }
        setIntent(intent);
        try {
            opened(uri);
        } catch (UnsatisfiedLinkError e) {
            Log.d(TAG, "a link came before the native code was ready, which opens on it", e);
        }
    }

    /** A link to {@code uri} was opened into the running app. Registered by the native code. */
    private static native void opened(String uri);

    /**
     * Opens the system picker for one existing document, or several when {@code multiple}, offering only {@code mimeTypes} unless it is empty. Callable from any thread; the answer arrives through {@link #answered} under {@code code}.
     */
    public void pick(int code, String[] mimeTypes, boolean multiple) {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType("*/*")
                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, multiple);
        if (mimeTypes.length > 0) {
            intent.putExtra(Intent.EXTRA_MIME_TYPES, mimeTypes);
        }
        start(code, intent);
    }

    /**
     * Opens the system picker for a new document of {@code mimeType}, pre-filled with {@code name} unless it is null. Callable from any thread; the answer arrives through {@link #answered} under {@code code}.
     */
    public void create(int code, String name, String mimeType) {
        Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType(mimeType);
        if (name != null) {
            intent.putExtra(Intent.EXTRA_TITLE, name);
        }
        start(code, intent);
    }

    private void start(int code, Intent intent) {
        runOnUiThread(() -> {
            try {
                startActivityForResult(intent, code);
            } catch (ActivityNotFoundException e) {
                Log.w(TAG, "no activity picks documents", e);
                deliver(code, NONE);
            }
        });
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        deliver(requestCode, resultCode == RESULT_OK ? uris(data) : NONE);
    }

    private static void deliver(int code, String[] uris) {
        try {
            answered(code, uris);
        } catch (UnsatisfiedLinkError e) {
            // A result can reach a process restarted under the picker before the native code registers, and such a process waits on no request.
            Log.w(TAG, "a document picker answered before the native code was ready", e);
        }
    }

    private static String[] uris(Intent data) {
        if (data == null) {
            return NONE;
        }
        ClipData clip = data.getClipData();
        if (clip != null) {
            String[] uris = new String[clip.getItemCount()];
            for (int i = 0; i < uris.length; i++) {
                uris[i] = clip.getItemAt(i).getUri().toString();
            }
            return uris;
        }
        Uri uri = data.getData();
        return uri == null ? NONE : new String[] {uri.toString()};
    }

    /** What the picker opened under {@code code} answered: the documents' URIs, empty when the user canceled. Registered by the native code. */
    private static native void answered(int code, String[] uris);

    /**
     * Tells {@link #connected} whether the device has a network, now and again as that changes, for as long as the process lives. Whether it can: the app has to ask for ACCESS_NETWORK_STATE in its manifest.
     */
    public static synchronized boolean watchNetwork(Context context) {
        ConnectivityManager manager = context.getSystemService(ConnectivityManager.class);
        if (manager == null || context.checkSelfPermission(Manifest.permission.ACCESS_NETWORK_STATE) != PackageManager.PERMISSION_GRANTED) {
            return false;
        }
        if (networkCallback != null) {
            manager.unregisterNetworkCallback(networkCallback);
        }
        networkCallback = new ConnectivityManager.NetworkCallback() {
            @Override
            public void onAvailable(Network network) {
                connected(true);
            }

            @Override
            public void onLost(Network network) {
                connected(false);
            }
        };
        // The callback says nothing of a device that has no network to begin with.
        if (manager.getActiveNetwork() == null) {
            connected(false);
        }
        manager.registerDefaultNetworkCallback(networkCallback);
        return true;
    }

    /** Whether the device has a network. Registered by the native code. */
    private static native void connected(boolean isAvailable);

    /** The name the document at {@code uri} shows the user, or null where its provider gives none. */
    public static String displayName(Context context, String uri) {
        try (Cursor cursor = openable(context, uri, OpenableColumns.DISPLAY_NAME)) {
            if (cursor == null || !cursor.moveToFirst() || cursor.isNull(0)) {
                return null;
            }
            return cursor.getString(0);
        }
    }

    /** The size in bytes of the document at {@code uri}, or -1 where its provider does not know it. */
    public static long size(Context context, String uri) {
        try (Cursor cursor = openable(context, uri, OpenableColumns.SIZE)) {
            if (cursor == null || !cursor.moveToFirst() || cursor.isNull(0)) {
                return -1;
            }
            return cursor.getLong(0);
        }
    }

    private static Cursor openable(Context context, String uri, String column) {
        return context.getContentResolver().query(Uri.parse(uri), new String[] {column}, null, null, null);
    }

    /** The whole contents of the document at {@code uri}. */
    public static byte[] read(Context context, String uri) throws IOException {
        try (InputStream in = context.getContentResolver().openInputStream(Uri.parse(uri))) {
            if (in == null) {
                throw new FileNotFoundException(uri);
            }
            ByteArrayOutputStream contents = new ByteArrayOutputStream();
            byte[] chunk = new byte[64 * 1024];
            for (int count = in.read(chunk); count != -1; count = in.read(chunk)) {
                contents.write(chunk, 0, count);
            }
            return contents.toByteArray();
        }
    }

    /** Writes {@code contents} as the whole of the document at {@code uri}; whether they were written. */
    public static boolean write(Context context, String uri, byte[] contents) {
        try (OutputStream out = context.getContentResolver().openOutputStream(Uri.parse(uri), "wt")) {
            if (out == null) {
                throw new FileNotFoundException(uri);
            }
            out.write(contents);
            return true;
        } catch (IOException | RuntimeException e) {
            Log.w(TAG, "could not write " + uri, e);
            return false;
        }
    }

    /** The MIME type of files with {@code extension}, given without the leading dot, or null where the system knows none. */
    public static String mimeType(String extension) {
        return MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension.toLowerCase(Locale.ROOT));
    }
}
