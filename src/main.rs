mod include;
mod utils;
use std::{collections::HashMap, fs::File, io::{Cursor, Read, Seek, SeekFrom}};
use binrw::BinReaderExt;
use clap::Parser;
use crate::include::*;
use crate::utils::*;

#[derive(Parser, Debug)]
struct Args {
    input: String,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    println!("input file: {}", args.input);
    let mut file = File::open(&args.input)?;

    //read superblock
    let sb: SquashfsSuperblock = file.read_le()?;
    if sb.magic_bytes != SQUASHFS_MAGIC_BYTES {
        return Err("[SB] invalid magic bytes".into());
    }
    if sb.block_log != sb.block_size.ilog2() as u16 {
        return Err("[SB] invalid block log".into());
    }
    if sb.version_major != 4 && sb.version_minor != 0 {
        return Err("[SB] invalid squashfs version".into());
    }

    println!("Squashfs superblock: {:#?}", sb);
    if sb.bytes_used > file.metadata().unwrap().len() {
        println!("[WARN] file size is smaller than squashfs used bytes!");
    }

    let flags = SuperblockFlags::from_bits_truncate(sb.flags);
    println!("Superblock active flags: {:#?}", flags);

    //MY
    let mut zlib_offsets: Vec<u64> = Vec::new();

    //read inode table(s)
    file.seek(SeekFrom::Start(sb.inode_table_start))?;

    let mut inode_table_all: Vec<u8> = Vec::new();
    let mut it_i = 0;
    while file.stream_position()? < sb.directory_table_start {  //The inode table starts at inode_table_start and ends at directory_table_start
        let inode_tbl_hdr: MetadataHeader = file.read_le()?;
        println!("\n[Inode table {}]\nSize: {}\nIs compressed: {}", it_i+1, inode_tbl_hdr.data_size(), inode_tbl_hdr.is_compressed());
        if inode_tbl_hdr.is_compressed() {
            zlib_offsets.push(file.stream_position()?); //MY
            println!("[ZLIBOFF] PUSHED {}", file.stream_position()?);
        }
        let mut inode_table = read_exact(&mut file, inode_tbl_hdr.data_size() as usize)?;
        if inode_tbl_hdr.is_compressed() {
            inode_table = decompress_zlib(&inode_table)?;
        }
        inode_table_all.append(&mut inode_table);
        it_i += 1;
    } 

    //hax
    let mut dir_table_max: u32 = 0;

    dump_file(&inode_table_all, "inode_table_all")?;
    let mut inode_table_rdr = Cursor::new(inode_table_all);
    for i in 0..sb.inode_count {
        let inode_hdr: InodeHeader = inode_table_rdr.read_le()?;
        println!("[INODE {}] Type: {}, Number: {}", i, inode_hdr.inode_type, inode_hdr.inode_number);
        if inode_hdr.inode_type == 1{
            let dir_inode: BasicDirectoryInode = inode_table_rdr.read_le()?;
            println!("  Directory Inode - Dir block start: {}, File size: {}, Block offset: {}, Parent inode: {}",
                    dir_inode.dir_block_start, dir_inode.file_size, dir_inode.block_offset, dir_inode.parent_inode_number);
            if dir_inode.dir_block_start > dir_table_max {
                dir_table_max = dir_inode.dir_block_start
            }
        }
        else if inode_hdr.inode_type == 2 {
            let file_inode: BasicFileInode = inode_table_rdr.read_le()?;
            // follows: A list of block sizes. 
            // If this file ends in a fragment, the size of this list is the number of full data blocks needed to store file_size bytes.
            // If this file does not have a fragment, the size of the list is the number of blocks needed to store file_size bytes, rounded up.
            // Each item in the list describes the (possibly compressed) size of a block.
            let mut block_sizes: Vec<FileBlock> = Vec::new();
            let block_sizes_count = 
               if file_inode.has_fragment() {
                    file_inode.file_size / sb.block_size
               } else {
                    (file_inode.file_size + sb.block_size - 1) / sb.block_size
               };
            for _ in 0..block_sizes_count {
                let b: FileBlock = inode_table_rdr.read_le()?;
                block_sizes.push(b);
            }
            println!("  File Inode - Blocks start: {}, File size: {}, Block sizes: {:?}",
                    file_inode.blocks_start, file_inode.file_size, block_sizes);

            let mut r = file_inode.blocks_start;
            for bl in block_sizes {
                if !bl.is_uncompressed() {
                    zlib_offsets.push(r as u64);
                    println!("[ZLIBOFF] PUSHED {}", r);
                }
                r += bl.size();
            }

            if file_inode.has_fragment() {
                println!("  File Inode - Fragment block index: {}, Block offset: {}",
                            file_inode.fragment_block_index, file_inode.block_offset);
            }
        }
        else if inode_hdr.inode_type == 8 {
            let ex_dir_inode: ExtendedDirectoryInode = inode_table_rdr.read_le()?;
            println!("  Extended directory inode");
        }
        else if inode_hdr.inode_type == 3 {
            let sym_inode: BasicSymlinkInode = inode_table_rdr.read_le()?;
            println!("  Symlink inode - target path: {}", sym_inode.target_path());
        }
        else {
            unimplemented!()
        }
    }


    //read directory table(s)
    file.seek(SeekFrom::Start(sb.directory_table_start))?;

    let mut dir_table_all: Vec<u8> = Vec::new();
    let mut dt_i = 0;
    while file.stream_position()? < sb.directory_table_start + dir_table_max as u64 + 2{
        let idir_tbl_hdr: MetadataHeader = file.read_le()?;
        println!("\n[Directory table {}]\nSize: {}\nIs compressed: {}", dt_i+1, idir_tbl_hdr.data_size(), idir_tbl_hdr.is_compressed());
        if idir_tbl_hdr.is_compressed() {
            zlib_offsets.push(file.stream_position()?); //MY
            println!("[ZLIBOFF] PUSHED {}", file.stream_position()?);
        }
        let mut dir_table = read_exact(&mut file, idir_tbl_hdr.data_size() as usize)?;
        if idir_tbl_hdr.is_compressed() {
            dir_table = decompress_zlib(&dir_table)?;
        }
        dir_table_all.append(&mut dir_table);
        dt_i += 1;
    } 

    dump_file(&dir_table_all, "dir_table_all")?;

    let mut dir_map: HashMap<u32, DirectoryEntry> = HashMap::new();

    let dir_table_len = dir_table_all.len() as u64;
    let mut dir_table_rdr = Cursor::new(dir_table_all);
    while dir_table_rdr.stream_position()? < dir_table_len {
        let dir_hdr: DirectoryHeader = dir_table_rdr.read_le()?;
        println!("[Directory Header] Count: {}, Start: {}, Base inode num: {}", dir_hdr.count, dir_hdr.start, dir_hdr.inode_number);
        for _ in 0..dir_hdr.count+1 {
            let dir_ent: DirectoryEntry = dir_table_rdr.read_le()?;
            let inode_num = dir_hdr.inode_number as i32 + dir_ent.inode_offset as i32;
            println!("  [DIR] Inode: {}, Name: {}", inode_num , dir_ent.name());
            dir_map.insert(inode_num as u32, dir_ent);
        }
    }

    //read fragment table(s)
    file.seek(SeekFrom::Start(sb.fragment_table_start))?;
    let fragment_table_count = (sb.fragment_entry_count + 512 - 1) / 512;
    println!("calc. fragment table count: {}", fragment_table_count);

    let mut fragment_table_locs: Vec<u64> = Vec::new();
    for i in 0..fragment_table_count {
        let loc: u64 = file.read_le()?;
        println!("- Fragment table loc {} - {}", i, loc);
        fragment_table_locs.push(loc);
    }

    let mut fragment_table_all: Vec<u8> = Vec::new();
    for (i, loc) in fragment_table_locs.iter().enumerate() {
        file.seek(SeekFrom::Start(*loc))?;
        let frg_tbl_hdr: MetadataHeader = file.read_le()?;
        println!("\n[Fragment table {} (loc: {})]\nSize: {}\nIs compressed: {}", i+1, loc, frg_tbl_hdr.data_size(), frg_tbl_hdr.is_compressed());
        if frg_tbl_hdr.is_compressed() {
            zlib_offsets.push(file.stream_position()?); //MY
            println!("[ZLIBOFF] PUSHED {}", file.stream_position()?);
        }
        let mut frg_table = read_exact(&mut file, frg_tbl_hdr.data_size() as usize)?;
        if frg_tbl_hdr.is_compressed() {
            frg_table = decompress_zlib(&frg_table)?;
        }
        fragment_table_all.append(&mut frg_table);
    }

    let mut frg_table_rdr = Cursor::new(fragment_table_all);
    for i in 0..sb.fragment_entry_count {
        let fragment: FragmentBlockEntry = frg_table_rdr.read_le()?;
        println!("[Fragment {}] Offset: {}, Size: {}, is uncompressed: {}", i, fragment.start, fragment.size(), fragment.is_uncompressed());
        if !fragment.is_uncompressed() {
            zlib_offsets.push(fragment.start); //MY
            println!("[ZLIBOFF] PUSHED {}", fragment.start);
        }
    }

    println!("\n\nZLIBOFF");
    for off in zlib_offsets {
        println!("{}", off);
    }

    Ok(())
}
