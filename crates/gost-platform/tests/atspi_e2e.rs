//! AT-SPI end to end: a real assistive-technology client reads our tree.
//!
//! Every other accessibility check in this repository inspects the logical
//! AccessKit snapshot we build. That proves the tree is *shaped* right; it
//! cannot prove the OS bridge actually publishes it. This test is the other
//! half: it launches the real windowed app, connects to the AT-SPI bus as a
//! client, and looks for our controls in the published tree.
//!
//! It is `#[ignore]` because it needs a session bus, an accessibility bus and
//! a display — none of which exist on a bare runner. CI runs it explicitly
//! under `dbus-run-session` (`.github/workflows/ci.yml`, Wayland job), which is
//! what makes it a real check rather than an aspiration.

#![cfg(target_os = "linux")]

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use atspi::AccessibilityConnection;

/// Finds our control in whatever the accessibility bus publishes.
///
/// Discovery is by CONTENT, not by application name: every application on the
/// bus reports an empty `name` here (measured: ~300 of them, all ""), so
/// matching on the process name finds nothing. What cannot lie is the control
/// we are looking for — a button labelled "Click me" only exists in our tree.
fn collect_roles(deadline: Instant) -> Result<Vec<(String, String)>, Box<dyn std::error::Error>> {
    let connection = zbus::block_on(AccessibilityConnection::new())?;
    // Register as an event listener, exactly like a screen reader does.
    //
    // This is not ceremony: AccessKit only ACTIVATES its tree once an
    // assistive client is detected, and detection happens through this
    // registration. A client that merely connects to the bus sees nothing —
    // measured in CI as "the AT-SPI bus published nothing", which is the
    // difference between "our bridge is broken" and "nobody asked it to wake
    // up".
    if let Err(error) = register_as_listener(&connection) {
        eprintln!("atspi e2e: could not register as an event listener: {error}");
    }
    let mut seen_apps = 0usize;
    while Instant::now() < deadline {
        let registry = zbus::block_on(connection.root_accessible_on_registry())?;
        let apps = zbus::block_on(registry.get_children())?;
        seen_apps = apps.len();
        for app_ref in apps {
            let app_path = app_ref.path().to_owned();
            let mut found = Vec::new();
            // A malformed or huge third-party tree must not hang the test.
            walk(&connection, &app_path, &mut found, 0)?;
            if found.iter().any(|(_, name)| name.contains("Click me")) {
                return Ok(found);
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    if std::env::var("ATSPI_E2E_DEBUG").is_ok() {
        eprintln!("atspi e2e: walked {seen_apps} application trees, no match");
    }
    Ok(Vec::new())
}

/// Registers this process with the registry the way an AT client does.
fn register_as_listener(
    connection: &AccessibilityConnection,
) -> Result<(), Box<dyn std::error::Error>> {
    use atspi::proxy::registry::RegistryProxy;
    let registry = zbus::block_on(RegistryProxy::new(connection.connection()))?;
    // The two events every screen reader subscribes to. AccessKit treats the
    // presence of a listener as "an AT is watching" and publishes.
    zbus::block_on(registry.register_event("object:state-changed"))?;
    zbus::block_on(registry.register_event("window:activate"))?;
    Ok(())
}

/// Depth-first walk of the published tree, collecting (role, name) pairs.
fn walk(
    connection: &AccessibilityConnection,
    path: &zbus::zvariant::ObjectPath<'_>,
    out: &mut Vec<(String, String)>,
    depth: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    if depth > 24 {
        // A published tree deeper than this is not our UI; the guard keeps a
        // cyclic/malformed tree from hanging the test.
        return Ok(());
    }
    let node = zbus::block_on(
        atspi::proxy::accessible::AccessibleProxy::builder(connection.connection())
            .path(path.clone())?
            .build(),
    )?;
    let role = zbus::block_on(node.get_role_name()).unwrap_or_default();
    let name = zbus::block_on(node.name()).unwrap_or_default();
    if !role.is_empty() {
        out.push((role, name));
    }
    for child_ref in zbus::block_on(node.get_children())? {
        let child = child_ref.path();
        walk(connection, child, out, depth + 1)?;
    }
    Ok(())
}

#[test]
#[ignore = "needs a session bus, an accessibility bus and a display; CI runs it under dbus-run-session"]
fn a_real_at_client_sees_our_controls() {
    // The app under test: the same windowed smoke, alive long enough to be
    // discovered, with the frame budget as its lifetime.
    // The app under test is an example, not a bin, so it is not reachable via
    // `CARGO_BIN_EXE_*`. `current_exe` is not reliable either: under a build
    // script it points into `target/<profile>/build/...`. Search the few
    // places it can be, and fail with the list rather than a bare ENOENT.
    let mut candidates = Vec::new();
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        for profile in ["debug", "release"] {
            candidates.push(
                std::path::Path::new(&manifest)
                    .join("../../target")
                    .join(profile)
                    .join("examples/smoke"),
            );
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent().map(std::path::Path::to_path_buf);
        while let Some(current) = dir {
            candidates.push(current.join("examples/smoke"));
            candidates.push(current.join("debug/examples/smoke"));
            dir = current.parent().map(std::path::Path::to_path_buf);
        }
    }
    let Some(smoke_path) = candidates.iter().find(|path| path.exists()).cloned() else {
        panic!("the smoke example is not built; looked in {candidates:#?}");
    };
    let mut child = Command::new(smoke_path)
        .env("GOST_SMOKE_FRAMES", "4000")
        .env("GOST_SMOKE_TIMEOUT", "60")
        .env("GOST_SMOKE_EXPECT_BACKEND", "any")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn the smoke app");

    let deadline = Instant::now() + Duration::from_secs(30);
    let found = collect_roles(deadline);
    let _ = child.kill();
    let _ = child.wait();

    let found = match found {
        Ok(found) => found,
        Err(error) => {
            // A missing bus is a SKIP here, not a failure: on a developer box
            // there is usually no accessibility bus, and failing would say
            // "our tree is broken" about something else entirely. But a skip
            // that looks like a pass is exactly the vacuous green this repo
            // keeps hunting, so CI sets `ATSPI_E2E_REQUIRE=1` and the test
            // fails there unless the bus really answered.
            // Not `is_ok()`: the script sets the variable to 0 for a lenient
            // local run, and checking presence alone made "0" strict — which
            // is how the very first version of this check was wrong.
            let strict = std::env::var("ATSPI_E2E_REQUIRE")
                .map(|value| value != "0" && !value.is_empty())
                .unwrap_or(false);
            if strict {
                panic!(
                    "ATSPI_E2E_REQUIRE=1 but the accessibility bus was not \
                     reachable: {error}. The CI job must provide dbus and \
                     at-spi2-core, otherwise this check proves nothing."
                );
            }
            eprintln!(
                "atspi e2e: skipped, no accessibility bus ({error}); \
                 set ATSPI_E2E_REQUIRE=1 to make that a failure"
            );
            return;
        }
    };

    assert!(
        !found.is_empty(),
        "the AT-SPI bus published nothing for our application"
    );
    let roles: Vec<&str> = found.iter().map(|(role, _)| role.as_str()).collect();
    // The smoke UI has a button and a text label. Both must be visible to a
    // screen reader as such — a bridge that publishes only a window would
    // pass a weaker assertion and help nobody.
    assert!(
        roles.iter().any(|role| role.contains("button")),
        "no button in the published tree, roles: {roles:?}"
    );
    assert!(
        found.iter().any(|(_, name)| name.contains("Click me")),
        "the button's label did not survive the bridge, tree: {found:?}"
    );
}
