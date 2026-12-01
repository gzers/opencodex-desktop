use std::{env,fs,io,path::{Path,PathBuf},time::{Duration,Instant}};
use windows024_native_proof::backend::{Registration,RegistrationState,PinnedDirectory};
fn main() -> io::Result<()> {
    let root=PathBuf::from(env::args_os().nth(1).expect("test root"));
    assert_eq!(root.parent(),Some(Path::new(r"C:/Users/marenben")));
    assert!(root.file_name().unwrap().to_string_lossy().starts_with("ocx-team88-ec71-fresh-"));
    let desktop=root.join("data/desktop");
    let deadline=Instant::now()+Duration::from_secs(5);
    let data=PinnedDirectory::open_private(&desktop)?;
    let home=PinnedDirectory::open_private(&root.join("data/opencodex/home"))?;
    let program=PinnedDirectory::open_private(&root.join("program"))?;
    let guard=fs::OpenOptions::new().read(true).write(true).open(desktop.join("manager-state/runtime-port-settings.json.lock"))?;
    guard.try_lock().map_err(io::Error::from)?;
    let state=Registration::observe(&data,&home,&program,deadline)?;
    if state!=RegistrationState::Fresh {return Err(io::Error::other(format!("Expected Fresh, found {state:?}")));}
    let mut reg=Registration::open(&data,&home,&program,deadline)?;
    reg.begin(state,deadline)?;
    drop(reg);
    assert_eq!(Registration::observe(&data,&home,&program,deadline)?,RegistrationState::Pending(1));
    println!("Fresh -> Pending(1) verified under HOME start lock");
    Ok(())
}
