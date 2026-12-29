// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

use super::*;

/// `./mk` exists, is executable, and passes `--no-workspace`. Without the flag
/// cargo-make 0.37 runs every task once per workspace member, and no config
/// key or environment variable turns that off.
#[test]
fn mk_holds_the_no_workspace_flag() -> Result<()> {
    let path = repo_root().join("mk");
    assert!(
        path.exists(),
        "`./mk` is missing: nothing has a way to run a task once"
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path)?.permissions().mode();
        assert!(
            mode & 0o111 != 0,
            "`./mk` is not executable (mode {mode:o}); the hooks and the workflow \
             call it directly, so they would fail with 126"
        );
    }

    let mk = read("mk")?;
    let tools = read(".mk/tools.sh")?;
    let tier = read(".mk/tier.sh")?;
    assert!(
        mk.contains(".mk/tools.sh"),
        "`./mk` does not source `.mk/tools.sh` where `cargo_make()` lives"
    );
    assert!(
        tools.contains("--no-workspace"),
        "`.mk/tools.sh` does not pass `--no-workspace`. Without it every task runs once \
         per workspace member; see the header comment in the file."
    );
    assert!(
        !mk.contains("exec cargo make")
            && !tools.contains("exec cargo make")
            && !tier.contains("exec cargo make"),
        "`cargo_make()` in `./mk` / `.mk/tools.sh` / `.mk/tier.sh` must not `exec`, otherwise `LOCAL_CI_GATES` \
         exits after the first `local:*` task instead of running the full loop"
    );
    Ok(())
}
