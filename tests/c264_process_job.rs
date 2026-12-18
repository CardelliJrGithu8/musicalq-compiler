#![cfg(all(windows, target_arch = "x86_64"))]

use musicalqcompiler::public_handoff::process_job::{JobStatus, ProcessJob};
use musicalqlang::table_resource::sha256;
use std::{
    env,
    ffi::OsString,
    fs,
    io::ErrorKind,
    num::NonZeroU32,
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

const CANCELLED: u32 = 0xC264;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const ORDINARY: &str = "24d6bed67984e149ec0c3ae1a9e4d4618dfc81f6b4da2e209b6b3b8cac14ce8e";

fn limit(value: u32) -> NonZeroU32 {
    NonZeroU32::new(value).unwrap()
}

fn root() -> PathBuf {
    env::var_os("C264_OUT").unwrap().into()
}

fn fixture_args(method: &str) -> Vec<OsString> {
    ["--ignored", "--exact", method, "--test-threads=1"]
        .map(OsString::from)
        .into()
}

fn fixture_child(method: &str) -> Command {
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .args(fixture_args(method))
        .creation_flags(CREATE_NO_WINDOW);
    command
}

fn record_pid(name: &str) {
    fs::write(root().join(name), std::process::id().to_string()).unwrap();
}

fn read_pid(root: &Path, name: &str) -> Option<u32> {
    fs::read_to_string(root.join(name)).ok()?.parse().ok()
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> RawHandle;
    fn QueryFullProcessImageNameW(
        process: RawHandle,
        flags: u32,
        buffer: *mut u16,
        length: *mut u32,
    ) -> i32;
}

fn member_executable(pid: u32) -> PathBuf {
    let process = unsafe { OpenProcess(0x1000, 0, pid) };
    assert!(!process.is_null(), "cannot inspect owned Job member {pid}");
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    let mut name = vec![0; 32_768];
    let mut length = name.len() as u32;
    assert_ne!(
        unsafe {
            QueryFullProcessImageNameW(process.as_raw_handle(), 0, name.as_mut_ptr(), &mut length)
        },
        0
    );
    PathBuf::from(OsString::from_wide(&name[..length as usize]))
}

fn until<T>(name: &str, mut probe: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        if let Some(observed) = probe() {
            return observed;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {name}");
        thread::sleep(Duration::from_millis(2));
    }
}

fn drained(job: &ProcessJob) -> JobStatus {
    until("Job to drain", || {
        let status = job.status().unwrap();
        (status.active_processes == 0 && status.root_exit_code.is_some()).then_some(status)
    })
}

#[test]
fn malformed_process_request_refuses_before_launch() {
    let relative = ProcessJob::spawn(Path::new("relative.exe"), &[], limit(1))
        .err()
        .unwrap();
    assert_eq!(relative.kind(), ErrorKind::InvalidInput);
    let nul = ProcessJob::spawn(
        &env::current_exe().unwrap(),
        &[OsString::from("nul\0value")],
        limit(1),
    )
    .err()
    .unwrap();
    assert_eq!(nul.kind(), ErrorKind::InvalidInput);
}

#[test]
#[ignore = "invoked only as the admitted C264 root fixture"]
fn c264_tree_root() {
    record_pid("root-started");
    let status = fixture_child("c264_tree_leaf").status().unwrap();
    assert!(status.success());
}

#[test]
#[ignore = "invoked only as the admitted C264 leaf fixture"]
fn c264_tree_leaf() {
    record_pid("leaf-started");
    until("leaf release", || {
        root().join("release-leaf").exists().then_some(())
    });
}

#[test]
#[ignore = "invoked only as the admitted C264 peer fixture"]
fn c264_peer() {
    record_pid("peer-started");
    until("peer release", || {
        root().join("release-peer").exists().then_some(())
    });
    fs::write(root().join("peer-finished"), b"ok").unwrap();
}

#[test]
#[ignore = "invoked only as the admitted active-process control"]
fn c264_capped_root() {
    let outcome = fixture_child("c264_capped_leaf").status();
    assert!(!outcome.is_ok_and(|status| status.success()));
    fs::write(root().join("cap-refused"), b"ok").unwrap();
}

#[test]
#[ignore = "the active-process control must keep this fixture from running"]
fn c264_capped_leaf() {
    fs::write(root().join("cap-leaf-ran"), b"unexpected").unwrap();
}

#[test]
#[ignore = "requires C264 reviewed host, exact compiler tools and bounded process-tree plan"]
fn owned_job_limits_and_terminates_its_tree_and_drains_a_real_compiler() {
    let root = root();
    fs::create_dir(&root).unwrap();
    let host = env::current_exe().unwrap();
    let victim = ProcessJob::spawn(&host, &fixture_args("c264_tree_root"), limit(2)).unwrap();
    let peer = ProcessJob::spawn(&host, &fixture_args("c264_peer"), limit(1)).unwrap();
    assert!(victim.contains_root(&victim).unwrap());
    assert!(peer.contains_root(&peer).unwrap());
    assert!(!victim.contains_root(&peer).unwrap());
    assert!(!peer.contains_root(&victim).unwrap());
    let (root_pid, leaf_pid, peer_pid) = until("both victim tree members and the peer", || {
        Some((
            read_pid(&root, "root-started")?,
            read_pid(&root, "leaf-started")?,
            read_pid(&root, "peer-started")?,
        ))
    });
    let members = victim.member_process_ids().unwrap();
    assert!(members.contains(&root_pid) && members.contains(&leaf_pid));
    assert!(!members.contains(&peer_pid));
    let system: PathBuf = env::var_os("SystemRoot").unwrap().into();
    let console = system.join("System32/conhost.exe").canonicalize().unwrap();
    let host = host.canonicalize().unwrap();
    for &pid in &members {
        let image = member_executable(pid).canonicalize().unwrap();
        assert_eq!(
            image,
            if pid == root_pid || pid == leaf_pid {
                &host
            } else {
                &console
            }
            .as_path()
        );
        println!("C264 victim member {pid} {}", image.display());
    }
    let live = victim.status().unwrap();
    assert_eq!(live.active_processes as usize, members.len());
    assert!(live.root_exit_code.is_none());
    let cancel_start = Instant::now();
    victim.terminate(CANCELLED).unwrap();
    assert_eq!(
        drained(&victim),
        JobStatus {
            active_processes: 0,
            total_processes: live.total_processes,
            root_exit_code: Some(CANCELLED)
        }
    );
    println!(
        "C264 terminated the owned tree and drained in {} us",
        cancel_start.elapsed().as_micros()
    );
    assert_eq!(peer.status().unwrap().root_exit_code, None);
    fs::write(root.join("release-peer"), b"ok").unwrap();
    assert_eq!(drained(&peer).root_exit_code, Some(0));
    assert_eq!(fs::read(root.join("peer-finished")).unwrap(), b"ok");

    let capped = ProcessJob::spawn(&host, &fixture_args("c264_capped_root"), limit(1)).unwrap();
    assert_eq!(drained(&capped).root_exit_code, Some(0));
    assert!(!root.join("cap-leaf-ran").exists());
    assert_eq!(fs::read(root.join("cap-refused")).unwrap(), b"ok");

    let python: PathBuf = env::var_os("C264_PYTHON").unwrap().into();
    let values = [
        "",
        "with spaces",
        "quoted\"value",
        "slash\\\"quote",
        "trailing\\",
        "musical-\u{266a}",
    ];
    let arg_receipt = root.join("literal args.bin");
    let script = "import pathlib,sys; pathlib.Path(sys.argv[1]).write_bytes(chr(0).join(sys.argv[2:]).encode('utf8'))";
    let mut args = vec![
        "-I".into(),
        "-S".into(),
        "-B".into(),
        "-c".into(),
        script.into(),
        arg_receipt.clone().into_os_string(),
    ];
    args.extend(values.map(OsString::from));
    let literal_args = ProcessJob::spawn(&python, &args, limit(1)).unwrap();
    assert_eq!(drained(&literal_args).root_exit_code, Some(0));
    assert_eq!(
        fs::read(&arg_receipt).unwrap(),
        values.join("\0").as_bytes()
    );

    let cli: PathBuf = env::var_os("C264_COMPILER").unwrap().into();
    let source: PathBuf = env::var_os("C264_SOURCE").unwrap().into();
    let output = root.join("public build with spaces");
    let args = [
        "build".into(),
        source.into_os_string(),
        "--abi".into(),
        "public".into(),
        "--backend".into(),
        "llvm".into(),
        "--public-storage".into(),
        "ssa".into(),
        "--out".into(),
        output.clone().into_os_string(),
    ];
    let compiler = ProcessJob::spawn(&cli, &args, limit(8)).unwrap();
    let complete = drained(&compiler);
    assert_eq!(complete.root_exit_code, Some(0));
    assert!(complete.total_processes > 1);
    assert_eq!(
        sha256(&fs::read(output.join("public-llvm.dll")).unwrap()),
        ORDINARY
    );
    println!("C264 active limit, literal argv, and exact compiler output pass; compiler Job had {} processes", complete.total_processes);
}
