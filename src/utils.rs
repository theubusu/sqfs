use std::{fs::OpenOptions, io::{self, Read, Write}, path::Path};
use flate2::read::ZlibDecoder;

pub fn decompress_zlib(data: &[u8]) -> io::Result<Vec<u8>> {
    let mut decoder = ZlibDecoder::new(data);
    let mut decompressed = Vec::new();
    decoder.read_to_end(&mut decompressed)?;

    Ok(decompressed)
}

pub fn read_exact<R: Read>(reader: &mut R, size: usize) -> io::Result<Vec<u8>> {
    let mut buf = vec![0u8; size];
    reader.read_exact(&mut buf)?;
    Ok(buf)
}

pub fn string_from_bytes(buf: &[u8]) -> String {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).to_string()
}

pub fn dump_file(data: &[u8], name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let filename = format!("_{}.bin", name);
    let output_path = Path::new("E:/_sq").join(&filename);
    
    let mut out_file = OpenOptions::new().write(true).create(true).open(output_path)?;
    out_file.write_all(&data)?;
        
    println!("[i] Saved {} to {}", name, filename);

    Ok(())
}