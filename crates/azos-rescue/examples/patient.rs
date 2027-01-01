//! A stand-in for AzOS, to try the rescue program: `azos-rescue patient.exe crash`.

#[cfg(windows)]
fn main() {
    use std::thread::sleep;
    use std::time::Duration;

    let how = std::env::args().nth(1).unwrap_or_default();
    let patient = azos_windows::rescue::Patient::from_env().expect("started by azos-rescue");
    if how == "silent" {
        sleep(Duration::from_secs(3600));
    }
    patient.ready().expect("the rescue program listens");
    println!("patient: ready");
    for _ in 0..10 {
        sleep(Duration::from_millis(50));
        patient.beat().expect("the rescue program listens");
    }
    match how.as_str() {
        // Gets a release ready, as AzOS does, then asks for it.
        "update" => {
            let program = std::env::current_exe().unwrap();
            let folder = program.parent().unwrap().join("update");
            if std::fs::rename(folder.join("later"), folder.join("new")).is_ok() {
                std::process::exit(azos_core::update::EXIT);
            }
        }
        "crash" => std::process::exit(3),
        "freeze" => sleep(Duration::from_secs(3600)),
        _ => {}
    }
}

#[cfg(not(windows))]
fn main() {}
