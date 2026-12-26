[logic]
use telar::Role;
use telar::preview::{by_role, by_text};

[previews "Built-in tags/lazy" layout:centered]

[preview "Default" signals(open:false name:String::new()) matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
col gap:12 width:240
    switch selected:open label:"Show the inspector"
    lazy when:$open
        box pad_x:12 pad_y:8 radius:8 stroke:$theme.control_border stroke_width:1
            input value:name placeholder:"Lazy" a11y_label:"Name"

[play]
canvas.expect_absent(by_role(Role::TextInput).named("Name"))?;
canvas.click(by_role(Role::Switch).named("Show the inspector"))?;
canvas.expect(by_role(Role::TextInput).named("Name"))?;
