use super::Process;
use std::{
    io::Read,
    process::{Command, Stdio},
};
#[test]
fn lease_fixture() {
    if std::env::var_os("VOIDEYE_TEST_PRIVATE_PIPE").is_some() {
        let mut b = [0];
        assert_eq!(std::io::stdin().read(&mut b).unwrap(), 0);
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        {
            if std::env::var_os("VOIDEYE_TEST_DELAY_INTEL_EOF").is_some() {
                std::thread::sleep(std::time::Duration::from_millis(1100));
            }
            if std::env::var_os("VOIDEYE_TEST_FAIL_INTEL_EOF").is_some() {
                std::process::exit(1);
            }
        }
        println!("LEASE_CLOSED_CLEANLY");
    }
}
#[test]
fn failed_start_fixture() {
    if std::env::var_os("VOIDEYE_TEST_FAILED_START").is_some() {
        eprintln!("macOS attachment FAIL: phase=1 AppKit frame=(0,0 1x1) expected=(100,100 1x1)");
        eprintln!("VoidEye: Wallpaper attachment is no longer safe; stopping.");
        std::process::exit(1);
    }
}
#[test]
fn failed_start_retains_native_reason_and_final_error_in_settings() {
    let mut process = Process::default();
    for _ in 0..2 {
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args([
            "--exact",
            "settings::children::lease_probe::failed_start_fixture",
            "--nocapture",
        ])
        .env("VOIDEYE_TEST_FAILED_START", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
        process.start_prepared(cmd).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let message = loop {
            if let Some(message) = process.poll() {
                break message;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "child exit diagnostic was not delivered"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert!(message.contains("phase=1 AppKit frame="), "{message}");
        assert!(
            message.contains("Wallpaper attachment is no longer safe"),
            "{message}"
        );
        assert_eq!(
            message.matches("phase=1 AppKit frame=").count(),
            1,
            "Start must reset stderr history"
        );
        assert!(!process.running());
    }
}
#[test]
fn normal_stop_closes_private_pipe_and_reaps_only_launched_child() {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "settings::children::lease_probe::lease_fixture",
            "--nocapture",
        ])
        .env("VOIDEYE_TEST_PRIVATE_PIPE", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut process = Process::default();
    process.child = Some(child);
    process.stop().unwrap();
    assert!(!process.running());
    process.stop().unwrap();
    let mut s = String::new();
    stdout.read_to_string(&mut s).unwrap();
    assert!(s.contains("LEASE_CLOSED_CLEANLY"));
}

#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
#[test]
fn intel_controller_allows_a_real_delayed_lease_exit_and_reaps_it() {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact","settings::children::lease_probe::lease_fixture","--nocapture"])
        .env("VOIDEYE_TEST_PRIVATE_PIPE","1")
        .env("VOIDEYE_TEST_DELAY_INTEL_EOF","1")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut process = Process::default();
    process.child = Some(child);
    process.intel_wallpaper = true;
    process.stop().unwrap();
    assert!(!process.running());
    let mut s=String::new();
    stdout.read_to_string(&mut s).unwrap();
    assert!(s.contains("LEASE_CLOSED_CLEANLY"));
}

#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
#[test]
fn intel_controller_reports_nonzero_exit_after_lease() {
    let mut cmd=Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact","settings::children::lease_probe::lease_fixture","--nocapture"])
        .env("VOIDEYE_TEST_PRIVATE_PIPE","1")
        .env("VOIDEYE_TEST_FAIL_INTEL_EOF","1")
        .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut process=Process::default();
    process.start_prepared(cmd).unwrap();
    process.intel_wallpaper=true;
    let err=process.stop().unwrap_err().to_string();
    assert!(err.contains("did not stop cleanly"),"{err}");
    assert!(!process.running());
}
