const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
const UTF8_NAMES: u16 = 1 << 11;
const VERSION: u16 = 20;
const NEW_YEAR_1980: u16 = 0x0021;

#[derive(Default)]
pub struct Zip {
    out: Vec<u8>,
    central: Vec<u8>,
    files: u16,
}

impl Zip {
    pub fn add(&mut self, path: &str, bytes: &[u8]) -> bool {
        let (Ok(size), Ok(at), Ok(name)) = (
            u32::try_from(bytes.len()),
            u32::try_from(self.out.len()),
            u16::try_from(path.len()),
        ) else {
            return false;
        };
        if self.files == u16::MAX {
            return false;
        }
        let mut shared = Vec::with_capacity(26);
        for n in [VERSION, UTF8_NAMES, 0, 0, NEW_YEAR_1980] {
            shared.extend(n.to_le_bytes());
        }
        for n in [crc32(bytes), size, size] {
            shared.extend(n.to_le_bytes());
        }
        shared.extend(name.to_le_bytes());
        shared.extend(0u16.to_le_bytes());

        self.out.extend(LOCAL.to_le_bytes());
        self.out.extend(&shared);
        self.out.extend(path.as_bytes());
        self.out.extend(bytes);

        self.central.extend(CENTRAL.to_le_bytes());
        self.central.extend(VERSION.to_le_bytes());
        self.central.extend(&shared);
        self.central.extend([0; 10]);
        self.central.extend(at.to_le_bytes());
        self.central.extend(path.as_bytes());
        self.files += 1;
        true
    }

    pub fn finish(mut self) -> Vec<u8> {
        let at = self.out.len() as u32;
        self.out.extend(&self.central);
        self.out.extend(END.to_le_bytes());
        self.out.extend([0; 4]);
        self.out.extend(self.files.to_le_bytes());
        self.out.extend(self.files.to_le_bytes());
        self.out.extend((self.central.len() as u32).to_le_bytes());
        self.out.extend(at.to_le_bytes());
        self.out.extend(0u16.to_le_bytes());
        self.out
    }
}

fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut bit = 0;
            while bit < 8 {
                c = if c & 1 == 1 {
                    0xedb8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
                bit += 1;
            }
            table[i] = c;
            i += 1;
        }
        table
    };
    !bytes.iter().fold(u32::MAX, |c, &b| {
        TABLE[((c ^ u32::from(b)) & 0xff) as usize] ^ (c >> 8)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums_match_the_standard() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn other_programs_can_open_it() {
        let mut zip = Zip::default();
        assert!(zip.add("Projects/Café.md", "# Café\n".as_bytes()));
        assert!(zip.add("empty.md", b""));
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("notes.zip");
        std::fs::write(&file, zip.finish()).unwrap();
        let script = "import sys,zipfile; z=zipfile.ZipFile(sys.argv[1]); assert z.testzip() is None; print('|'.join(z.namelist())); print(z.read(z.namelist()[0]).decode(), end='')";
        let Ok(out) = std::process::Command::new("python3")
            .args(["-I", "-c", script])
            .arg(&file)
            .env("PYTHONIOENCODING", "utf-8")
            .output()
        else {
            return;
        };
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            "Projects/Café.md|empty.md\n# Café\n"
        );
    }
}
