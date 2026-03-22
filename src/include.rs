use binrw::BinRead;
use bitflags::bitflags;

pub static SQUASHFS_MAGIC_BYTES: [u8; 4] = *b"hsqs";

#[derive(BinRead, Debug)]
pub struct SquashfsSuperblock {
    pub magic_bytes: [u8; 4],           //hsqs
    pub inode_count: u32,               //The number of inodes stored in the inode table
    pub modification_time: u32,
    pub block_size: u32,        
    pub fragment_entry_count: u32,      //The number of entries in the fragment table
    pub compression_id: u16,            //1 - GZIP, 2 - LZMA, 3 - LZO, 4 - XZ, 5 - LZ4, 6 - ZSTD
    pub block_log: u16,                 //log2 of block_size
    pub flags: u16,             
    pub id_count: u16,                  //The number of entries in the id lookup table
    pub version_major: u16,             //should be 4
    pub version_minor: u16,             //should be 0
    pub root_inode_ref: u64,            //"A reference to the inode of the root directory of the archive"
    pub bytes_used: u64,                //size of squashfs archive
    pub id_table_start: u64,            //Offset of ID table
    pub xattr_id_table_start: u64,      //[OPTIONAL] Offset of Xattr table - Xattrs for items in the archive
    pub inode_table_start: u64,         //Offset of Inode table - Metadata (ownership, permissions, etc) for items in the archive
    pub directory_table_start: u64,     //Offset of directory table - Directory listings, including file names, and references to inodes
    pub fragment_table_start: u64,      //[OPTIONAL] Offset of fragment table - Description of fragment locations within the Datablocks & Fragments section
    pub export_table_start: u64,        //[OPTIONAL] Offset of export table - A mapping from inode numbers to disk locations, required for NFS export
}

bitflags! {
    #[derive(Debug)]
    pub struct SuperblockFlags: u16 {
        const UNCOMPRESSED_INODES   = 0x0001;   //Inodes are stored uncompressed. For backward compatibility reasons, UID/GIDs are also stored uncompressed.
        const UNCOMPRESSED_DATA     = 0x0002;   //Data are stored uncompressed
        const CHECK                 = 0x0004;   //Unused in squashfs 4+. Should always be unset
        const UNCOMPRESSED_FRAGMENTS= 0x0008;   //Fragments are stored uncompressed
        const NO_FRAGMENTS          = 0x0010;   //Fragments are not used. Files smaller than the block size are stored in a full block.
        const ALWAYS_FRAGMENTS      = 0x0020;   //If the last block of a file is smaller than the block size, it will be instead stored as a fragment
        const DUPLICATES            = 0x0040;   //Data has been deduplicated - Identical files are recognized, and stored only once
        const EXPORTABLE            = 0x0080;   //Filesystem has support for export via NFS (The export table is populated)
        const UNCOMPRESSED_XATTRS   = 0x0100;   //Xattrs are stored uncompressed.
        const NO_XATTRS             = 0x0200;   //There are no Xattrs in the archive.
        const COMPRESSOR_OPTIONS    = 0x0400;   //The compression options section is present
        const UNCOMPRESSED_IDS      = 0x0800;   //The ID table is uncompressed.
    }
}

pub enum CompressionType {
    Gzip = 1,
    Lzma,
    Lzo,
    Xz,
    Lz4,
    Zstd,
}

#[derive(BinRead, Debug)]
pub struct MetadataHeader {
    val: u16,
}
impl MetadataHeader {
    pub fn data_size(&self) -> u16 {
        self.val & 0x7FFF
    }
    pub fn is_compressed(&self) -> bool {
        self.val & 0x8000 != 1
    }
}

#[derive(BinRead, Debug)]
pub struct InodeHeader {
    pub inode_type: u16,
    pub permissions: u16,
    pub uid_idx: u16,
    pub gid_idx: u16,
    pub modified_time: u32,
    pub inode_number: u32,
}

//INODE TYPES
//1 - Basic Directory
#[derive(BinRead, Debug)]
pub struct BasicDirectoryInode {
    pub dir_block_start: u32,       // The location of the of the block in the Directory Table where the directory entry information starts
    pub hard_link_count: u32,       // The number of hard links to this directory.
    pub file_size: u16,             // Total (uncompressed) size in bytes of the entries in the Directory Table, including headers plus 3. The extra 3 bytes are for a virtual "." and ".." item in each directory which is not written, but can be considered to be part of the logical size of the directory.
    pub block_offset: u16,          // The (uncompressed) offset within the block in the Directory Table where the directory entry information starts
    pub parent_inode_number: u32,   // The inode_number of the parent of this directory. If this is the root directory, this will be 1
}

//2 - Basic File
#[derive(BinRead, Debug)]
pub struct BasicFileInode {
    pub blocks_start: u32,          // The offset from the start of the archive where the data blocks are stored
    pub fragment_block_index: u32,  // The index of a fragment entry in the fragment table which describes the data block the fragment of this file is stored in. If this file does not end with a fragment, this should be 0xFFFFFFFF
    pub block_offset: u32,          // The (uncompressed) offset within the fragment data block where the fragment for this file. Information about the fragment can be found at fragment_block_index. The size of the fragment can be found as file_size % superblock.block_size If this file does not end with a fragment, the value of this field is undefined (probably zero)
    pub file_size: u32,             //The (uncompressed) size of this file
}
impl BasicFileInode {
    pub fn has_fragment(&self) -> bool {
        self.fragment_block_index != 0xFFFFFFFF
    }
}

#[derive(BinRead, Debug)]
pub struct FileBlock {
    val: u32,
}
impl FileBlock {
    pub fn size(&self) -> u32 {
        self.val & (1 << 24) - 1
    }
    pub fn is_uncompressed(&self) -> bool {
        (self.val & 1 << 24) != 0
    }
}

//3 - Basic Symlink
#[derive(BinRead, Debug)]
pub struct BasicSymlinkInode {
    pub hard_link_count: u32,
    pub target_size: u32,
    #[br(count=target_size)] target_path_bytes: Vec<u8>,
}
impl BasicSymlinkInode {
    pub fn target_path(&self) -> String {
        crate::utils::string_from_bytes(&self.target_path_bytes)
    }
}

//4 - Basic Block Device
//5 - Basic Char Device
//6 - Basic Fifo
//7 - Basic Socket

//8 - Extended Directory
#[derive(BinRead, Debug)]
pub struct ExtendedDirectoryInode {
    pub hard_link_count: u32,
    pub file_size: u32,
    pub dir_block_start: u32,
    pub parent_inode_number: u32,
    pub index_count: u16,
    pub block_offset: u16,
    pub xattr_idx: u32,
    #[br(count=index_count)] pub index: Vec<ExtendedDirectoryIndex>,
}

#[derive(BinRead, Debug)]
pub struct ExtendedDirectoryIndex {
    _unk1: u32,
    _unk2: u32,
    pub name_size: u32,
    #[br(count=name_size+1)] name_bytes: Vec<u8>,
}

//9 - Extended File
//10 - Extended Symlink
//11 - Extended Block Device
//12 - Extended Char Device
//13 - Extended Fifo
//14 - Extended Socket

#[derive(BinRead, Debug)]
pub struct DirectoryHeader {
    pub count: u32,             //One less than the number of entries following the header (why?)
    pub start: u32,             //The starting byte offset of the block in the Inode Table where the inodes are stored
    pub inode_number: u32,      //An arbitrary inode number. The entries that follow store their inode number as a difference to this. Typically the inode numbers are allocated in a continuous sequence for all children of a directory and the header simply stores the first one. Hard links of course break the sequence and require a new header if they are further away than +/- 32k of this number. Inode number allocation and picking of the reference could of course be optimized to prevent this.
}

#[derive(BinRead, Debug)]
pub struct DirectoryEntry {
    pub offset: u16,           //An offset into the uncompressed inode metadata block
    pub inode_offset: i16,     //The difference of this inode's number to the reference stored in the header
    pub inode_type: u16,       //The inode type. For extended inodes, the corresponding basic type is stored here instead
    pub name_size: u16,         // 	One less than the size of the entry name
    #[br(count=name_size+1)] name_bytes: Vec<u8>, //The file name of the entry without a trailing null byte
    
}
impl DirectoryEntry {
    pub fn name(&self) -> String {
        crate::utils::string_from_bytes(&self.name_bytes)
    }
}

#[derive(BinRead, Debug)]
pub struct FragmentBlockEntry {
    pub start: u64, //The offset within the archive where the fragment block starts
    val: u32,
    _unused: u32,   //This field is unused
}
impl FragmentBlockEntry {
    pub fn size(&self) -> u32 {
        self.val & (1 << 24) - 1
    }
    pub fn is_uncompressed(&self) -> bool {
        (self.val & 1 << 24) != 0
    }
}