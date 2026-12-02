//! Deterministic synthetic compressor recording.
use plantbench::table::format_timestamp;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

pub fn write_demo(path: &Path) -> std::io::Result<()> {
    let mut file = BufWriter::new(File::create(path)?);
    write!(
        file,
        "time,lube_oil_pressure,bearing_temperature,vibration,flow_transmitter"
    )?;
    for i in 4..40 {
        write!(file, ",signal_{i:02}")?;
    }
    writeln!(file)?;
    let mut seed = 0x2026_0614_u64;
    for i in 0..7200 {
        write!(file, "{}", format_timestamp(1_767_225_600.0 + i as f64))?;
        for j in 0..40 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let random = ((seed >> 32) as u32 as f64 / u32::MAX as f64) - 0.5;
            let mut x = 100.0 + random;
            if j == 0 && i >= 5160 {
                x -= (i - 5160) as f64 * 0.05;
            }
            if j == 1 && i >= 5460 {
                x += (i - 5460) as f64 * 0.05;
            }
            if j == 2 && i >= 5640 {
                x = 100.0 + random * 10.0;
            }
            if j == 3 && i >= 5820 {
                x = 100.0;
            }
            if (4..16).contains(&j) && i >= 6000 {
                x += 20.0;
            }
            if j == 16 {
                x += i as f64 * 0.001;
            }
            if j == 17 && i >= 2000 {
                x += 20.0;
            }
            write!(file, ",{x:.6}")?;
        }
        writeln!(file)?;
    }
    file.flush()
}
