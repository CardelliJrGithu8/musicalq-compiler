//! Compare prepared cold/warm requests with independently built cache keys.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{
    artifact::Backend, cache::{Cache, Factory, Identity, Request, Status}, public,
};
use musicalqlang::table_resource::sha256;
use std::{env, fs, path::PathBuf};

const SMALL: &str = include_str!("../docs/development/C209/public_tables.aud");
const BOUNDARY: &str = include_str!("../docs/development/C217/boundary.aud");
const PAYLOAD: [&str; 6] = ["obj", "dll", "map", "descriptor.bin", "plan", "metadata.json"];

#[test]
fn prepared_requests_preserve_keys_and_native_payloads() {
    let root = env::var_os("C225_CONSTRUCTION_OUT").map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir().join(format!("musicalq-cache-preparation-{}", std::process::id())));
    assert!(root.is_absolute());
    fs::create_dir(&root).unwrap();
    let cache = Cache::open(&root.join("cache"), Identity::current().unwrap()).unwrap();

    let small = musicalqlang::compile(SMALL, None).unwrap();
    let mut maximum = musicalqlang::compile(BOUNDARY, Some("NativeEventBoundary")).unwrap();
    maximum.tables[1].elements = (-32768..32768).map(|value| (value as f32).to_bits()).collect();
    let mut changed = maximum.clone();
    *changed.tables[1].elements.last_mut().unwrap() = 32766.5f32.to_bits();
    let foreign = public::lower(&changed).unwrap();
    assert_eq!(public::Layout::new(&maximum, &foreign).unwrap_err(),
        "public Program and Plan differ in exact executable meaning/layout");

    let mut keys = Vec::new();
    for (label, program, events, image_sha) in [
        ("small-ordinary", &small, false, Some("b4d15cab30e07e92eb49271f6665279fddcb70af93f1cc5a2f06add89d980afe")),
        ("small-event", &small, true, Some("6c593ccddddba628587685192d9f66c6bd5272a2eeb91b7432503f9104d9ce25")),
        ("maximum", &maximum, true, Some("ff440fd84695d1cbbd5ae9287d8780b299589ed0c6119105db22d73aec5c1c3d")),
        ("changed-final-word", &changed, true, None),
    ] {
        let request = Request::Public {
            program, backend: Backend::Native, opt: 3, events, storage: public::Storage::Legacy,
            options: public::LlvmOptions::default(), factory: Factory::NativeTables,
        };
        let reference = cache.key(&request).unwrap();
        let canonical = reference.json();
        let cold = cache.build(&request, &root.join(format!("{label}-cold"))).unwrap();
        let warm = cache.build(&request, &root.join(format!("{label}-warm"))).unwrap();
        assert_eq!(cold.status, Status::Miss("no entry".into()), "{}", cold.summary());
        assert!(cold.stored.starts_with("stored "), "{}", cold.summary());
        assert_eq!(warm.status, Status::Hit, "{}", warm.summary());
        for outcome in [&cold, &warm] {
            assert!(outcome.key.as_ref().unwrap().json() == canonical, "{label}: key differs");
        }
        assert!(fs::read(cache.entry(&reference).join("key.json")).unwrap() == canonical.as_bytes());
        for extension in PAYLOAD {
            let file = format!("public-native.{extension}");
            let bytes = fs::read(cold.directory.join(&file)).unwrap();
            assert!(fs::read(warm.directory.join(&file)).unwrap() == bytes, "{label}: {file} differs");
            if let ("dll", Some(expected)) = (extension, image_sha) {
                assert_eq!(sha256(&bytes), expected, "{label}: linked image changed");
            }
        }
        let receipt = format!("{}\n{}\n", cold.summary(), warm.summary());
        fs::write(root.join(format!("{label}.txt")), receipt).unwrap();
        keys.push(reference);
    }
    assert_ne!(keys[0].abi, keys[1].abi);
    assert_eq!(keys[2].abi, keys[3].abi);
    assert_eq!(keys[2].layout, keys[3].layout);
    assert!(keys[2].descriptor != keys[3].descriptor);
    assert_ne!(keys[2].hash(), keys[3].hash());
}
