//! Independently encoded documented ASUS lighting reports. No firmware writes or
//! arbitrary command interface. Raw support is opt-in and restricted to the
//! original Ally and Ally X with the expected Aura HID descriptor.
#[cfg(target_os = "linux")]
use std::os::fd::AsRawFd;
use std::{fs, path::PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Channel { id: u8, len: usize, feature: bool }
pub struct HidDevice {
    pub path: PathBuf,
    aura: Channel,
    driver: Option<Channel>,
}

fn read_num(b: &[u8]) -> u32 {
    b.iter().enumerate().fold(0, |acc, (i, x)| acc | ((*x as u32) << (8 * i)))
}

// Inspect the actual report descriptor, including 64-byte firmware variants.
// Only the documented Aura vendor collection is eligible; no blind hidraw probing.
fn channels(d: &[u8]) -> Option<(Channel, Option<Channel>)> {
    let (mut i, mut page, mut usage, mut id, mut size, mut count, mut depth) = (0,0u32,0u32,0u32,0u32,0u32,0u32);
    let mut aura = false;
    let mut qualified = false;
    // HID report sizes are aggregate per ID and type, even across collections.
    let mut bits = [[0u32; 2]; 2];
    let mut aura_report = false;
    let mut stack = Vec::new();
    while i < d.len() {
        let p=d[i]; i+=1;
        if p==0xfe { return None; }
        let n=match p&3 {3=>4,x=>x as usize};
        if i+n>d.len(){return None;}
        let v=read_num(&d[i..i+n]);i+=n;
        match p&0xfc {
            0x04=>page=v,0x08=>usage=v,0x74=>size=v,0x84=>id=v,0x94=>count=v,
            0xa4=>{if stack.len()>8{return None;} stack.push((page,id,size,count));},
            0xb4=>{let (p,r,s,c)=stack.pop()?;page=p;id=r;size=s;count=c;},
            0xa0=>{if depth==0 {aura=(page==0xff31&&usage==0x79)||usage==0xff310079; qualified|=aura;}depth+=1;usage=0;},
            0xc0=>{if depth==0{return None;}depth-=1;if depth==0{aura=false;}usage=0;},
            0x90|0xb0=>{
                if let Some(idx)=match id {0x5d=>Some(0),0x5a=>Some(1),_=>None} {
                    let kind=if p&0xfc==0xb0{0}else{1};
                    bits[idx][kind]=bits[idx][kind].checked_add(size.checked_mul(count)?)?;
                    if idx==0 && aura {aura_report=true;}
                }
                usage=0;
            },
            0x80=>usage=0,
            _=>{}
        }
    }
    if depth!=0 || !stack.is_empty() || !qualified || !aura_report{return None;}
    let select=|idx:usize,id:u8| -> Option<Channel> {
        for (kind,b) in bits[idx].iter().enumerate(){
            if b%8==0 {
                let len=(b/8+1) as usize;
                if matches!(len,16|17|64|65) {return Some(Channel{id,len,feature:kind==0});}
            }
        }
        None
    };
    Some((select(0,0x5d)?,select(1,0x5a)))
}
fn pid(model:&str)->Option<&'static str>{
    if model.contains("RC71L"){Some("00001ABE")}
    else if model.contains("RC72L"){Some("00001B4C")}
    else{None}
}
fn candidates(model:&str) -> Result<Vec<(PathBuf,String,Option<(Channel,Option<Channel>)>)>,String>{
    let product=pid(model).ok_or("Unknown model")?;
    let expected=format!("HID_ID=0003:00000B05:{product}");
    let entries=fs::read_dir("/sys/class/hidraw").map_err(|_| "No hidraw devices")?;
    let mut found=Vec::new();
    for e in entries.flatten(){
        let name=e.file_name();let Some(n)=name.to_str() else{continue};
        if !n.strip_prefix("hidraw").is_some_and(|x|!x.is_empty()&&x.bytes().all(|b|b.is_ascii_digit())){continue;}
        let dev=e.path().join("device");
        let info=fs::read_to_string(dev.join("uevent")).unwrap_or_default().to_ascii_uppercase();
        if !info.lines().any(|l|l==expected){continue;}
        let iface=fs::read_to_string(dev.join("../bInterfaceNumber")).unwrap_or_default().trim().to_owned();
        let descriptor=fs::read(dev.join("report_descriptor"));
        let caps=descriptor.as_ref().ok().and_then(|d|channels(d));
        let summary=format!("interface={} descriptor={} bytes; Aura report={:?}",if iface.is_empty(){"unknown"}else{&iface},descriptor.as_ref().map_or(0,|d|d.len()),caps);
        let summary=if caps.is_none() && (iface=="02"||iface.is_empty()){
            if let Ok(d)=descriptor {format!("{summary}; report descriptor (hex): {}",d.iter().take(4096).map(|b|format!("{b:02x}")).collect::<String>())}else{summary}
        }else{summary};
        // Typical N-KEY vendor interface is 02. The unique exact Aura usage is additionally required.
        found.push((PathBuf::from("/dev").join(n),summary,if iface.is_empty()||iface=="02"{caps}else{None}));
    }
    Ok(found)
}
pub fn diagnostics(model:&str)->String{
    match candidates(model){
        Ok(v)=>v.into_iter().map(|(p,s,_)|format!("{}: {s}",p.display())).collect::<Vec<_>>().join("\n"),
        Err(e)=>e
    }
}
pub fn discover(model:&str)->Result<HidDevice,String>{
    let mut matches=candidates(model)?.into_iter().filter_map(|(path,_,c)|c.map(|(aura,driver)|HidDevice{path,aura,driver})).collect::<Vec<_>>();
    if matches.len()!=1{return Err(format!("Expected one supported Aura vendor interface; found {}. Run allyrgb diagnose. No raw command sent.",matches.len()));}
    Ok(matches.remove(0))
}
pub type Report = [u8; 17];
pub fn effect(
    mode: &str,
    rgb: [u8; 3],
    speed: &str,
    direction: &str,
) -> Result<[Report; 3], String> {
    let m = match mode {
        "static" => 0,
        "breathe" => 1,
        "chroma" => 2,
        "rainbow" => 3,
        _ => return Err("Unsupported effect; choose static, breathe, chroma, or rainbow".into()),
    };
    let speed = match speed {
        "slow" => 0xe1,
        "medium" => 0xeb,
        "fast" => 0xf5,
        _ => return Err("Choose slow, medium or fast".into()),
    };
    let direction = match direction {
        "left" => 1,
        "right" => 0,
        _ => return Err("Choose left or right".into()),
    };
    let mut config = [0; 17];
    config[0] = 0x5d;
    config[1] = 0xb3;
    config[3] = m;
    if m < 2 { config[4..7].copy_from_slice(&rgb); }
    if m != 0 {
        config[7] = speed;
        config[8] = direction;
    }
    let mut commit = [0; 17];
    commit[0] = 0x5d;
    commit[1] = 0xb5;
    let mut apply = [0; 17];
    apply[0] = 0x5d;
    apply[1] = 0xb4;
    Ok([config, commit, apply])
}
pub fn hardware_brightness(n: u32) -> Result<Report, String> {
    if n > 100 {
        return Err("Brightness must be 0..100".into());
    }
    let level = match n {
        0 => 0,
        1..=33 => 1,
        34..=66 => 2,
        _ => 3,
    };
    let mut r = [0; 17];
    r[..5].copy_from_slice(&[0x5d, 0xba, 0xc5, 0xc4, level]);
    Ok(r)
}
// Volatile direct RGB packet: four 24-bit zones; not an Aura flash commit.
pub fn zone_frame(colors:[[u8;3];4])->Report{
    let mut r=[0;17];r[..4].copy_from_slice(&[0x5a,0xd1,0x08,0x0c]);
    for (i,c) in colors.iter().enumerate(){r[4+i*3..7+i*3].copy_from_slice(c);}
    r
}
pub fn power(p: [bool; 4]) -> Report {
    let mut r = [0; 17];
    r[..4].copy_from_slice(&[0x5d, 0xd1, 0x09, 0x01]);
    r[4] = p
        .iter()
        .enumerate()
        .fold(0u8, |v, (i, b)| v | ((*b as u8) << i));
    r
}
#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn ioctl(fd: i32, request: usize, ...) -> i32;
}
impl HidDevice {
    pub fn supports_zones(&self)->bool{self.driver.is_some_and(|d|d.len>=16)}
    pub fn description(&self)->String {
        format!("Aura {:02X}/{} bytes ({}){}",self.aura.id,self.aura.len,if self.aura.feature{"feature"}else{"output"},self.driver.map(|c|format!("; driver {:02X}/{} bytes ({})",c.id,c.len,if c.feature{"feature"}else{"output"})).unwrap_or_default())
    }
    pub fn send(&self, reports:&[Report])->Result<(),String>{
        #[cfg(not(target_os="linux"))]
        { let _=reports;Err("Linux required".into()) }
        #[cfg(target_os="linux")]
        {
            use std::io::Write;
            let mut f=fs::OpenOptions::new().read(true).write(true).open(&self.path)
                .map_err(|e|format!("{}: {e}. Check temporary access instructions.",self.path.display()))?;
            let mut send=|c:Channel,bytes:&[u8]|->Result<(),String>{
                if bytes.len()>c.len{return Err("Report exceeds descriptor size".into());}
                let mut payload=vec![0;c.len];payload[..bytes.len()].copy_from_slice(bytes);payload[0]=c.id;
                if c.feature{
                    let request=(3usize<<30)|(c.len<<16)|((b'H' as usize)<<8)|0x06;
                    let n=unsafe{ioctl(f.as_raw_fd(),request,payload.as_mut_ptr())};
                    if n!=c.len as i32{return Err(format!("Report {:02X} command {:02X}: returned {n}: {}. Stopped; physical state unverified.",c.id,payload[1],std::io::Error::last_os_error()));}
                }else{
                    let n=f.write(&payload).map_err(|e|format!("Output report {:02X}: {e}",c.id))?;
                    if n!=payload.len(){return Err("Short output report, stopped".into());}
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
                Ok(())
            };
            // The modern Ally driver uses 0x5A for lighting commands. Legacy firmware
            // only exposes 0x5D. Use descriptor-sized reports and never retry a failed write.
            let c=self.driver.unwrap_or(self.aura);
            // Re-enter the documented ASUS LED page on explicit effect changes.
            // This is not a zone-sync, controller remapping, or firmware command.
            if reports.first().is_some_and(|p|p[1]==0xb3) && self.driver.is_some(){
                send(self.aura,&[0x5d,0xb9])?;
                send(self.aura,b"\x5dASUS Tech.Inc.")?;
            }
            for report in reports{
                if report[0]==0x5a && report[1..4]==[0xd1,0x08,0x0c] && !self.supports_zones(){return Err("No verified direct four-zone report".into());}
                let end=report.iter().rposition(|&b|b!=0).map_or(2,|i|(i+1).max(2));
                send(c,&report[..end])?;
            }
            Ok(())
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn effect_bytes() {
        let p = effect("rainbow", [1, 2, 3], "medium", "left").unwrap();
        assert_eq!(&p[0][..9], &[0x5d, 0xb3, 0, 3, 0, 0, 0, 0xeb, 1]);
        assert_eq!(p[1][1], 0xb5);
        assert_eq!(p[2][1], 0xb4);
        assert!(effect("anything", [0; 3], "slow", "left").is_err());
    }
    #[test]
    fn brightness_levels() {
        assert_eq!(hardware_brightness(0).unwrap()[4], 0);
        assert_eq!(hardware_brightness(50).unwrap()[4], 2);
        assert_eq!(hardware_brightness(100).unwrap()[4], 3);
        assert!(hardware_brightness(101).is_err());
    }
    #[test]
    fn zone_packet(){
        let r=zone_frame([[1,2,3],[4,5,6],[7,8,9],[10,11,12]]);
        assert_eq!(&r[..16],&[0x5a,0xd1,0x08,0x0c,1,2,3,4,5,6,7,8,9,10,11,12]);
    }
    #[test]
    fn power_bits() {
        assert_eq!(power([true, false, false, true])[4], 9);
        assert_eq!(power([false; 4])[4], 0);
    }
    #[test]
    fn descriptor_requires_aura_and_valid_size() {
        let mut d=vec![0x06,0x31,0xff,0x09,0x79,0xa1,1,0x85,0x5d,0x75,8,0x95,16,0xb1,2,0xc0];
        assert_eq!(channels(&d).unwrap().0,Channel{id:0x5d,len:17,feature:true});
        d[12]=63;
        assert_eq!(channels(&d).unwrap().0.len,64);
        // 0x5A output report in same vendor collection.
        d.pop();
        d.extend([0x85,0x5a,0x95,63,0x91,2,0xc0]);
        assert_eq!(channels(&d).unwrap().1,Some(Channel{id:0x5a,len:64,feature:false}));
        d[4]=0x80;
        assert!(channels(&d).is_none());
        d[4]=0x79;d[12]=7;
        assert!(channels(&d).is_none());
        assert!(channels(&d[..14]).is_none());
    }
}
