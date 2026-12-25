use crate::windows_platform;
use sha2::{Digest,Sha256};
use std::{collections::BTreeMap,fs::{self,File},io::Read,path::{Component,Path,PathBuf}};
#[cfg(windows)] const NODE_RESOURCE:&str="runtime/node.exe";
#[cfg(not(windows))] const NODE_RESOURCE:&str="runtime/node";

struct VerifiedBundle { node: PathBuf, entry: PathBuf }

fn hash_file(path: &Path) -> Result<String, String> {
    let mut f=File::open(path).map_err(|_|"Could not inspect bundled OpenCode companion.")?;
    let mut h=Sha256::new();let mut b=[0u8;65536];
    loop {let n=f.read(&mut b).map_err(|_|"Could not verify bundled OpenCode companion.")?;if n==0{break;}h.update(&b[..n]);}
    Ok(format!("{:x}", h.finalize()))
}

fn collect_files(root:&Path, p:&Path, out:&mut BTreeMap<String,String>, max:usize)->Result<(),String>{
    let m=fs::symlink_metadata(p).map_err(|_|"OpenCode companion is missing.")?;
    if m.file_type().is_symlink(){return Err("OpenCode companion contains a symbolic link.".into());}
    #[cfg(unix)] { use std::os::unix::fs::MetadataExt; if m.mode()&0o6022!=0 || ![0,unsafe{libc::geteuid()}].contains(&m.uid()){return Err("OpenCode companion file permissions are unsafe.".into());} }
    #[cfg(windows)] if !crate::windows_platform::trusted_resource(p){return Err("OpenCode companion resource permissions or reparse path are unsafe.".into());}
    if m.is_dir(){for entry in fs::read_dir(p).map_err(|_|"Could not enumerate OpenCode companion.")?{collect_files(root,&entry.map_err(|_|"Could not enumerate OpenCode companion file.")?.path(),out,max)?;}return Ok(());}
    if !m.is_file()||out.len()>=max{return Err("Unexpected OpenCode companion file.".into());}
    let name=p.strip_prefix(root).map_err(|_|"Invalid companion resource path.")?.components().map(|c|match c{Component::Normal(s)=>s.to_str().ok_or("Invalid companion filename."),_=>Err("Invalid companion path.")}).collect::<Result<Vec<_>,_>>()?.join("/");
    out.insert(name,hash_file(p)?);Ok(())
}

fn verified_bundle_from_manifest(root:&Path, manifest:&str)->Result<VerifiedBundle,String>{
    #[cfg(not(windows))]
    let canonical=root.canonicalize().map_err(|_|"Cannot locate verified companion.")?;
    #[cfg(not(windows))]
    if !root.is_absolute()||canonical!=root{return Err("OpenCode companion resource path is not canonical.".into());}
    #[cfg(windows)]
    let canonical=crate::windows_platform::canonical_local_path(root).map_err(|_|"Cannot locate canonical Windows companion resources.")?;
    #[cfg(windows)]
    if !crate::windows_platform::trusted_resource(root){return Err("Windows companion resource path is not trusted.".into());}
    let root=canonical.as_path();
    let mut expected=BTreeMap::new();
    for line in manifest.lines(){let(sha,name)=line.split_once("  ").ok_or("Invalid companion manifest.")?;if sha.len()!=64||!sha.bytes().all(|b|b.is_ascii_hexdigit())||name.len()>512||name.contains('\\')||name.starts_with('/')||name.split('/').any(|s|s.is_empty()||s==".."||s==".")||expected.insert(name.to_owned(),sha.to_owned()).is_some(){return Err("Invalid companion manifest.".into());}}
    if expected.is_empty()||expected.len()>10_000{return Err("Invalid companion manifest.".into());}
    let mut actual=BTreeMap::new();collect_files(root,root,&mut actual,expected.len())?;
    if actual!=expected||!expected.contains_key(NODE_RESOURCE)||!expected.contains_key("companion.mjs"){return Err("Bundled OpenCode companion integrity check failed.".into());}
    #[cfg(unix)] { use std::os::unix::fs::MetadataExt; if fs::metadata(root.join("runtime/node")).map_err(|_|"Cannot inspect bundled Node runtime.")?.mode()&0o111==0{return Err("Bundled Node runtime is not executable.".into());} }
    Ok(VerifiedBundle{node:root.join(NODE_RESOURCE),entry:root.join("companion.mjs")})
}

pub fn check(root:&Path,manifest:&str)->Result<(),String>{
    let _bundle=verified_bundle_from_manifest(root,manifest)?;
    Ok(())
}
pub fn first_untrusted(root:&Path)->Result<Option<(String,usize)>,String>{
    let root=windows_platform::canonical_local_path(root).map_err(|_|"Cannot locate diagnostic root.")?;
    let mut pending=vec![root.clone()];let mut max=0usize;
    while let Some(p)=pending.pop(){let n=p.to_string_lossy().encode_utf16().count();max=max.max(n);
        if !windows_platform::trusted_resource(&p){return Ok(Some((p.strip_prefix(&root).map_err(|_|"Unexpected diagnostic path.")?.to_string_lossy().into_owned(),n)));}
        if p.is_dir(){let entries=fs::read_dir(&p).map_err(|_|"Cannot enumerate diagnostic root.")?;for e in entries{pending.push(e.map_err(|_|"Unexpected diagnostic entry.")?.path());}}
    }
    println!("Native resource path maximum UTF-16 length: {max}");
    Ok(None)
}
