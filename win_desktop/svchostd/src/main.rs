use svchostd::SvcHostManager;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut mgr = SvcHostManager::load_from_toml("services.toml")
        .unwrap_or_else(|e| panic!("Failed to load services.toml: {}", e));

    // Support `svchostd -k <group>` or `svchostd sc <cmd>`
    if args.get(1).map(|s| s.as_str()) == Some("-k") {
        let grp = args.get(2).map(|s| s.as_str());
        mgr.start_group(grp);
        println!("{}", mgr.sc_cli(&["query"]));
    } else if args.get(1).map(|s| s.as_str()) == Some("sc") {
        mgr.start_group(None);
        let sub: Vec<&str> = args[2..].iter().map(|s| s.as_str()).collect();
        println!("{}", mgr.sc_cli(&sub));
    } else {
        mgr.start_group(None);
        println!("{}", mgr.sc_cli(&["query"]));
    }
}
