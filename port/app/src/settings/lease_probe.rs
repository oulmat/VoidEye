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
        println!("LEASE_CLOSED_CLEANLY");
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
