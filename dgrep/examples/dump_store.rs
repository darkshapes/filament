//! Diagnostic dump of an LMDB vector store: probes each expected named
//! sub-database and reports whether it exists and how many entries it holds,
//! then dumps chunk/file metadata when the layout is intact.
//!
//!   cargo run -p dgrep --example dump_store -- <db_path>

use heed::types::{Bytes, Str};
use heed::EnvOpenOptions;

const MAP_SIZE: usize = 10 * 1024 * 1024 * 1024;
const EXPECTED: [&str; 4] = ["vectors", "chunks", "file_metadata", "db_metadata"];

fn main() -> anyhow::Result<()> {
    let db_path = std::env::args()
        .nth(1)
        .expect("usage: dump_store <db_path>");
    let path = std::path::Path::new(&db_path);

    let env = unsafe {
        EnvOpenOptions::new()
            .map_size(MAP_SIZE)
            .max_dbs(10)
            .open(path)?
    };
    // heed ties reader slots to threads; one txn per probe keeps slot use at 1.
    let mut present = 0;
    for name in EXPECTED {
        let rtxn = env.read_txn()?;
        let db = env.open_database::<Str, Bytes>(&rtxn, Some(name))?;
        match db {
            Some(db) => {
                println!("{name}: {} entries", db.iter(&rtxn)?.count());
                present += 1;
            }
            None => println!("{name}: MISSING"),
        }
    }

    let layout_ok = present == EXPECTED.len();
    if !layout_ok {
        println!("layout incomplete; stopping before metadata dump");
        return Ok(());
    }

    // Read chunks and file metadata raw: `open_readonly` refuses an unbuilt
    // index, which is exactly the state worth dumping.
    let rtxn = env.read_txn()?;
    let chunks: heed::Database<
        heed::types::U32<heed::byteorder::BigEndian>,
        heed::types::SerdeBincode<dgrep::vectordb::ChunkMetadata>,
    > = env
        .open_database(&rtxn, Some("chunks"))?
        .expect("just probed");
    let file_metadata: heed::Database<Str, heed::types::SerdeBincode<dgrep::vectordb::FileMeta>> =
        env.open_database(&rtxn, Some("file_metadata"))?
            .expect("just probed");

    let mut chunk_ids: Vec<u32> = Vec::new();
    for item in chunks.iter(&rtxn)? {
        let (id, meta) = item?;
        chunk_ids.push(id);
        println!(
            "chunk {id}: path={} lines={}-{} kind={}",
            meta.path, meta.start_line, meta.end_line, meta.kind
        );
    }
    chunk_ids.sort();
    println!("chunk ids: {chunk_ids:?}");
    for item in file_metadata.iter(&rtxn)? {
        let (path, meta) = item?;
        println!("tracked: {path} chunk_ids={:?}", meta.chunk_ids);
    }
    Ok(())
}
