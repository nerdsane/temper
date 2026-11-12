use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleFile {
    pub path: String,
    pub text: String,
}

pub fn bundle_of_files(files: &[BundleFile]) -> Vec<u8> {
    if let [one] = files {
        return one.text.as_bytes().to_vec();
    }
    let mut sorted: Vec<&BundleFile> = files.iter().collect();
    sorted.sort_by(|one, other| one.path.cmp(&other.path));
    let mut bytes = Vec::new();
    for file in sorted {
        bytes.extend_from_slice(format!("{} {}\n", file.text.len(), file.path).as_bytes());
        bytes.extend_from_slice(file.text.as_bytes());
        bytes.push(b'\n');
    }
    bytes
}
