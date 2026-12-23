//! Explicitly authenticated, narrowly scoped administration. No browser password,
//! shell execution, persistent authorization rules, arbitrary device path or file input.
use super::{Res, err, model, supported, sys_led, device, profile, save_state};
use std::{env, fs, io::Write, os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt}, os::fd::AsRawFd, path::Path, process::{self, Command}};
const SYS: &str = "/usr/bin/systemctl";
const PROFILE_UNIT: &str = "allyrgb-profile.service";
const RESUME_UNIT: &str = "allyrgb-resume.service";
const DIR: &str = "/etc/allyrgb";
const UNITS: &str = "/etc/systemd/system";
unsafe extern "C" { fn flock(fd:i32, op:i32)->i32; }
#[derive(Debug, PartialEq)]
pub enum Action { Sync(profile::Profile), Stop, Grant, Revoke, SleepGrant, SleepRevoke }

pub fn parse(args:&[&str], root:bool)->Res<Action> {
    match args {
        ["profile-stop"] if !root => Ok(Action::Stop),
        ["stop"] if root => Ok(Action::Stop),
        ["permission-grant"] if !root => Ok(Action::Grant),
        ["permission-revoke"] if !root => Ok(Action::Revoke),
        ["permission-sleep-grant"] if !root => Ok(Action::SleepGrant),
        ["permission-sleep-revoke"] if !root => Ok(Action::SleepRevoke),
        ["grant"] if root => Ok(Action::Grant),
        ["revoke"] if root => Ok(Action::Revoke),
        ["sleep-grant"] if root => Ok(Action::SleepGrant),
        ["sleep-revoke"] if root => Ok(Action::SleepRevoke),
        [name, rest @ ..] if (!root && *name=="profile-activate") || (root && *name=="sync") => {
            Ok(Action::Sync(profile::Profile::parse(&rest.join(" "))?))
        }
        _ => Err("Unknown or invalid administrative action".into())
    }
}
pub fn is_ui_action(s:&str)->bool {
    matches!(s,"profile-activate"|"profile-stop"|"permission-grant"|"permission-revoke"|"permission-sleep-grant"|"permission-sleep-revoke")
}
impl Action {
    fn arguments(&self)->Vec<String>{
        match self {
            Self::Sync(p)=>std::iter::once("sync".into()).chain(p.encode().split_whitespace().map(str::to_owned)).collect(),
            Self::Stop=>vec!["stop".into()],Self::Grant=>vec!["grant".into()],Self::Revoke=>vec!["revoke".into()],
            Self::SleepGrant=>vec!["sleep-grant".into()],Self::SleepRevoke=>vec!["sleep-revoke".into()],
        }
    }
}
// pkexec authenticates the explicit action through the OS agent. Its terminal
// fallback runs sudo in a real Konsole window, not through the browser.
pub fn ui_command(raw:&[&str])->Res<(Command,bool)>{
    let terminal=raw.last()==Some(&"--terminal");
    let args=if terminal {&raw[..raw.len()-1]} else {raw};
    let a=parse(args,false)?;
    let m=model();
    if !supported(&m){return Err("Unsupported hardware; no administrative action taken.".into());}
    if let Action::Sync(p)=&a { save_state(&m,"profile",&p.encode())?; }
    let exe=env::current_exe().map_err(err)?;
    let mut cmd=if terminal {
        let mut c=Command::new("/usr/bin/konsole");
        c.args(["--nofork","--hold","-e","/usr/bin/sudo"]).arg(&exe);c
    }else{
        let mut c=Command::new("/usr/bin/pkexec");
        c.arg("--disable-internal-agent").arg(&exe);c
    };
    cmd.arg("admin-root").args(a.arguments());
    Ok((cmd,terminal))
}
fn caller()->Res<u32>{
    if unsafe{super::geteuid()}!=0 {return Err("Administrator authentication is required.".into());}
    let value=env::var("PKEXEC_UID").or_else(|_|env::var("SUDO_UID")).map_err(|_|"Use pkexec or sudo from your desktop session.")?;
    value.parse::<u32>().ok().filter(|n|*n>0 && *n!=u32::MAX).ok_or("Invalid authenticated desktop UID".into())
}
fn secure_dir(p:&Path,create:bool)->Res<()>{
    if create && !p.exists(){ fs::DirBuilder::new().mode(0o755).create(p).map_err(err)?; }
    let m=fs::symlink_metadata(p).map_err(err)?;
    if !m.is_dir() || m.uid()!=0 || m.mode()&0o022!=0 {return Err(format!("Refusing unsafe root directory {}",p.display()));}
    Ok(())
}
fn root_lock()->Res<fs::File>{
    let f=fs::OpenOptions::new().write(true).create(true).mode(0o600).custom_flags(0x20000|0x800).open("/run/allyrgb-admin.lock").map_err(err)?;
    let m=f.metadata().map_err(err)?;
    if !m.is_file()||m.uid()!=0||m.mode()&0o022!=0{return Err("Unsafe admin lock".into());}
    if unsafe{flock(f.as_raw_fd(),2|4)}!=0{return Err("Another Ally RGB administrative action is running.".into());}
    Ok(f)
}
fn atomic(p:&Path,bytes:&[u8],mode:u32)->Res<()> {
    let parent=p.parent().ok_or("Invalid installation path")?;
    secure_dir(parent,false)?;
    let tmp=parent.join(format!(".allyrgb-{}-{}.tmp",process::id(),p.file_name().unwrap_or_default().to_string_lossy()));
    let mut f=fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp).map_err(err)?;
    let result=(||->Res<()>{f.write_all(bytes).map_err(err)?;f.set_permissions(fs::Permissions::from_mode(mode)).map_err(err)?;f.sync_all().map_err(err)?;fs::rename(&tmp,p).map_err(err)})();
    if result.is_err(){let _=fs::remove_file(&tmp);}
    result
}
fn systemctl(args:&[&str])->Res<()> {
    let o=Command::new(SYS).args(["--no-ask-password","--no-pager"]).args(args).output().map_err(err)?;
    if !o.status.success(){return Err(format!("systemctl {}: {}",args[0],String::from_utf8_lossy(&o.stderr).trim()));}
    Ok(())
}
fn acl(m:&str,uid:u32,grant:bool)->Res<String>{
    let d=device(m)?;
    // Pin the validated character device via an open descriptor instead of
    // applying ACLs to a possibly replaced /dev/hidrawN path.
    let f=fs::OpenOptions::new().read(true).custom_flags(0x20000|0x800).open(&d.path).map_err(err)?;
    let metadata=f.metadata().map_err(err)?;
    let n=d.path.file_name().and_then(|s|s.to_str()).ok_or("Invalid HID node")?;
    let id=super::read(format!("/sys/class/hidraw/{n}/dev")).ok_or("HID node disappeared")?;
    let (major,minor)=id.split_once(':').ok_or("Invalid HID device number")?;
    let major=major.parse::<u64>().map_err(err)?;let minor=minor.parse::<u64>().map_err(err)?;
    let devno=metadata.rdev();
    let actual_major=((devno>>8)&0xfff)|((devno>>32)&0xfffff000);
    let actual_minor=(devno&0xff)|((devno>>12)&0xffffff00);
    if !metadata.file_type().is_char_device() || (major,minor)!=(actual_major,actual_minor) || device(m)?.path!=d.path {return Err("Aura device changed; refresh and retry.".into());}
    let pinned=format!("/proc/{}/fd/{}",process::id(),f.as_raw_fd());
    let spec=if grant{format!("u:{uid}:rw")}else{format!("u:{uid}")};
    let o=Command::new("/usr/bin/setfacl").arg(if grant{"-m"}else{"-x"}).arg(spec).arg(pinned).output().map_err(|e|format!("setfacl unavailable: {e}"))?;
    if !o.status.success(){return Err(format!("Temporary ACL change failed: {}",String::from_utf8_lossy(&o.stderr).trim()));}
    Ok(if grant{"Temporary Aura access granted to your desktop user."}else{"Temporary Aura ACL removed."}.into())
}
fn sleep(m:&str,uid:u32,grant:bool)->Res<String>{
    let p=sys_led(m).ok_or("No supported LED driver")?.join("sleep_animation");
    let md=fs::metadata(&p).map_err(err)?;
    if !md.is_file(){return Err("Sleep animation attribute unavailable".into());}
    if grant && md.uid()!=0 && md.uid()!=uid {return Err("Sleep attribute belongs to another user; no change.".into());}
    if !grant && md.uid()!=uid {return Ok("No user-owned sleep attribute to revoke.".into());}
    std::os::unix::fs::chown(&p,Some(if grant{uid}else{0}),None).map_err(err)?;
    Ok(if grant{"Temporary sleep LED access granted; setting unchanged."}else{"Default sleep LED ownership restored."}.into())
}
pub fn root(args:&[&str])->Res<String>{
    let uid=caller()?;
    let a=parse(args,true)?;
    let m=model();
    if !supported(&m){return Err("Unsupported hardware; no administrative action taken.".into());}
    let _lock=root_lock()?;
    match a{
        Action::Sync(p)=>{
            if p.brightness>0 && p.mode!="off" {
                let d=device(&m)?;
                if p.animated()&&!d.supports_zones(){return Err("Four-zone direct reports unavailable".into());}
            } else if sys_led(&m).is_none(){return Err("No supported LED driver for Off profile".into());}
            secure_dir(Path::new(DIR),true)?; secure_dir(Path::new(UNITS),false)?;
            if Path::new(UNITS).join(PROFILE_UNIT).exists(){systemctl(&["stop",PROFILE_UNIT])?;}
            // Copy the authenticated running executable itself, not a browser-supplied path.
            let binary=fs::read("/proc/self/exe").map_err(err)?;
            atomic(&Path::new(DIR).join("allyrgb"),&binary,0o755)?;
            atomic(&Path::new(DIR).join("profile"),p.encode().as_bytes(),0o644)?;
            atomic(&Path::new(UNITS).join(PROFILE_UNIT),include_bytes!("../packaging/systemd/allyrgb-profile.service"),0o644)?;
            atomic(&Path::new(UNITS).join(RESUME_UNIT),include_bytes!("../packaging/systemd/allyrgb-resume.service"),0o644)?;
            systemctl(&["daemon-reload"])?;
            systemctl(&["enable",PROFILE_UNIT,RESUME_UNIT])?;
            systemctl(&["restart",PROFILE_UNIT])?;
            Ok("Profile installed and restoration enabled. Service started; verify physical effect.".into())
        }
        Action::Stop=>{
            if !installed(){return Ok("Restoration is not installed.".into());}
            systemctl(&["disable","--now",RESUME_UNIT,PROFILE_UNIT])?;
            systemctl(&["stop",PROFILE_UNIT])?;
            Ok("Restoration disabled and animation worker stopped. Saved profile retained.".into())
        }
        Action::Grant=>acl(&m,uid,true),Action::Revoke=>acl(&m,uid,false),
        Action::SleepGrant=>sleep(&m,uid,true),Action::SleepRevoke=>sleep(&m,uid,false),
    }
}
pub fn installed()->bool {Path::new(UNITS).join(PROFILE_UNIT).is_file() && Path::new(UNITS).join(RESUME_UNIT).is_file()}
pub fn enabled()->bool {Path::new(UNITS).join("multi-user.target.wants").join(PROFILE_UNIT).exists()&&Path::new(UNITS).join("sleep.target.wants").join(RESUME_UNIT).exists()}
pub fn run_state()->String {
    if !installed(){return "not-installed".into();}
    Command::new(SYS).args(["show","--property=ActiveState","--value",PROFILE_UNIT]).output().ok()
        .filter(|o|o.status.success()).map(|o|String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|v|matches!(v.as_str(),"active"|"activating"|"deactivating"|"inactive"|"failed")).unwrap_or_else(||"unknown".into())
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn strict_admin(){
        assert_eq!(parse(&["permission-grant"],false).unwrap(),Action::Grant);
        assert!(parse(&["permission-grant","/dev/hidraw1"],false).is_err());
        assert!(parse(&["profile-stop","extra"],false).is_err());
        assert!(parse(&["admin-root","stop"],false).is_err());
        assert!(parse(&["sync","starlight","#123456","fast","left","50"],true).is_ok());
        assert!(parse(&["sync","strobe","#123456","fast","left","99","/tmp/file"],true).is_err());
        assert!(parse(&["profile-activate","shell","#123456","fast","left","50"],false).is_err());
        assert!(parse(&["grant","/dev/hidraw1"],true).is_err());
    }
}
