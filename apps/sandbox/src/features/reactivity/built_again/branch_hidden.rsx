[logic]
let open = signal(true);

[view]
col gap:8
    switch selected:open label:"Show the inspector"
    col shown:$open
        let locked = signal(false)
        checkbox selected:locked label:"Lock the layer"
