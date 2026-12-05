//! `ss-rust fixture-load <file.yml>` – YamlFixture::writeInto() a new FixtureFactory, then the fixture IDs
//! (class identifier id per line) for tools/fixture-compare.sh.

use framework::dev::fixture_factory::FixtureFactory;
use framework::dev::yaml_fixture::YamlFixture;

pub fn run(file: &str, db: &framework::orm::DbConfig, base: &std::path::Path) -> String {
    let conn = framework::orm::pool(db, 2).get_conn().expect("db");
    let ds = framework::orm::DataStore::new(conn, base.to_path_buf());
    let mut factory = FixtureFactory::new();
    let mut out = String::new();
    let res = YamlFixture::new(file, base).and_then(|f| f.write_into(&ds, &mut factory));
    if let Err(e) = res {
        out.push_str(&format!("ERROR {e}\n"));
    }
    for (class, ids) in &factory.get_fixtures().0 {
        for (identifier, id) in ids {
            out.push_str(&format!("{class} {identifier} {id}\n"));
        }
    }
    out
}
