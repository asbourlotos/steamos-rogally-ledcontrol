//! Profile parsing and independently animated four-zone colors.
//! No arbitrary shell commands or raw user-provided packets.
use super::{Res, model, supported, device, sys_led, brightness_at, rgb, protocol};
use std::{fs, io::Read, thread, time::{Duration, Instant}};

pub const SYSTEM_PROFILE: &str = "/etc/allyrgb/profile";
const PALETTE:[[u8;3];9]=[[190,85,255],[30,170,255],[0,210,150],[255,75,125],[255,150,45],[105,110,255],[240,220,170],[40,220,235],[230,80,230]];
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Profile {pub mode:String,pub color:String,pub speed:String,pub direction:String,pub brightness:u32}

impl Profile {
    pub fn parse(s:&str)->Res<Self>{
        if s.len()>160{return Err("Profile too long".into());}
        let a=s.split_whitespace().collect::<Vec<_>>();
        if a.len()!=5{return Err("Profile format: MODE COLOR SPEED DIRECTION BRIGHTNESS".into());}
        let [mode,color,speed,direction,brightness]=[a[0],a[1],a[2],a[3],a[4]];
        if !matches!(mode,"off"|"static"|"breathe"|"chroma"|"rainbow"|"starlight"|"comet"|"strobe"|"wave"|"scanner"){return Err("Unknown profile effect".into());}
        if color!="random"{rgb(color)?;}
        if !matches!(speed,"slow"|"medium"|"fast"){return Err("Choose slow, medium, or fast".into());}
        if !matches!(direction,"left"|"right"){return Err("Choose left or right".into());}
        let brightness:u32=brightness.parse().map_err(|_|"Invalid brightness")?;
        if brightness>100{return Err("Brightness must be 0–100".into());}
        Ok(Self{mode:mode.into(),color:color.into(),speed:speed.into(),direction:direction.into(),brightness})
    }
    pub fn encode(&self)->String{format!("{} {} {} {} {}",self.mode,self.color,self.speed,self.direction,self.brightness)}
    pub fn animated(&self)->bool{matches!(self.mode.as_str(),"starlight"|"comet"|"strobe"|"wave"|"scanner")&&self.brightness>0}
    fn strobe_period(&self)->u64{match self.speed.as_str(){"slow"=>2000,"medium"=>1000,_=>500}}
    fn period(&self)->u64{match self.speed.as_str(){"slow"=>4400,"medium"=>1400,_=>425}}
}
pub fn bounded_file(path:&str)->Res<Profile>{
    // The system configuration is installed root-owned. Never follow a symlink or an
    // unbounded file from a root service; never interpret settings as shell code.
    #[cfg(target_os="linux")]
    use std::os::unix::fs::OpenOptionsExt;
    let mut opt=fs::OpenOptions::new();opt.read(true);
    #[cfg(target_os="linux")]
    opt.custom_flags(0x20000|0x800); // O_NOFOLLOW | O_NONBLOCK on x86-64 Linux
    let f=opt.open(path).map_err(|e|format!("Cannot read profile: {e}"))?;
    let m=f.metadata().map_err(|e|e.to_string())?;
    if !m.is_file() || m.len()>160{return Err("Invalid profile file".into());}
    #[cfg(target_os="linux")]
    {
        use std::os::unix::fs::MetadataExt;
        if path==SYSTEM_PROFILE && (m.uid()!=0 || m.mode()&0o022!=0){return Err("System profile must be owned by root, not group/world writable".into());}
    }
    let mut s=String::new();f.take(161).read_to_string(&mut s).map_err(|e|e.to_string())?;
    Profile::parse(&s)
}
struct Rng(u64);
impl Rng{
    fn new()->Res<Self>{let mut b=[0;8];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut b)).map_err(|e|e.to_string())?;Ok(Self(u64::from_le_bytes(b).max(1)))}
    fn next(&mut self)->u64{let mut x=self.0;x^=x<<13;x^=x>>7;x^=x<<17;self.0=x;x}
    fn color(&mut self)->[u8;3]{PALETTE[(self.next() as usize)%PALETTE.len()]}
}
pub fn choose_color(value:&str)->Res<[u8;3]>{if value=="random"{Ok(Rng::new()?.color())}else{rgb(value)}}
fn scale(c:[u8;3],amount:f64)->[u8;3]{c.map(|v|((v as f64)*amount.clamp(0.,1.)).round() as u8)}
struct Star {start:u64,duration:u64,color:[u8;3]}
struct Scene {stars:[Star;4],rng:Rng,base:[u8;3],random:bool,period:u64}
impl Scene {
    fn new(p:&Profile)->Res<Self>{
        let mut rng=Rng::new()?;let base=if p.color=="random"{rng.color()}else{rgb(&p.color)?};let period=p.period();
        let stars=std::array::from_fn(|_|Star{start:rng.next()%period,duration:period+(rng.next()%(period/2)),color:if p.color=="random"{rng.color()}else{base}});
        Ok(Self{stars,rng,base,random:p.color=="random",period})
    }
    fn frame(&mut self,now:u64)->[[u8;3];4]{
        for star in &mut self.stars {
            if now>=star.start+star.duration {
                star.start=now+self.rng.next()%(self.period/2+1);
                star.duration=self.period+self.rng.next()%(self.period/2+1);
                star.color=if self.random{self.rng.color()}else{self.base};
            }
        }
        std::array::from_fn(|i|{let s=&self.stars[i];let x=if now<s.start{0.}else{((now-s.start) as f64/s.duration as f64).clamp(0.,1.)};let glow=(std::f64::consts::PI*x).sin().powi(2);scale(s.color,0.035+0.965*glow)})
    }
}
fn comet_frame(now:u64,period:u64,color:[u8;3],left:bool)->[[u8;3];4]{
    let phase=(now as f64/period as f64)%4.;
    std::array::from_fn(|i|{let pos=if left{3-i}else{i} as f64;let distance=(phase-pos+4.)%4.;scale(color,0.04+0.96*(1.-distance/2.).max(0.).powi(2))})
}
// Each zone is a solid RGB color; temporal interpolation makes waves and sweeps.
fn strobe_frame(now:u64,period:u64,color:[u8;3])->[[u8;3];4] {
    [if now%period<period/2{color}else{[0,0,0]};4]
}
fn wave_frame(now:u64,period:u64,color:[u8;3],next:[u8;3],left:bool)->[[u8;3];4] {
    let phase=now as f64/period as f64;
    let blend=phase.fract();
    let mixed=std::array::from_fn(|i|((1.-blend)*color[i] as f64+blend*next[i] as f64).round() as u8);
    std::array::from_fn(|i|{let k=if left{3-i}else{i};let x=phase+k as f64/4.;scale(mixed,0.06+0.94*(0.5+0.5*(x*std::f64::consts::TAU).sin()))})
}
fn scanner_frame(now:u64,period:u64,color:[u8;3],left:bool)->[[u8;3];4] {
    let t=(now as f64/period as f64)%6.;
    let pos=if t<=3.{t}else{6.-t};let pos=if left{3.-pos}else{pos};
    std::array::from_fn(|i|scale(color,0.025+0.975*(1.-(i as f64-pos).abs()/1.7).max(0.).powi(2)))
}
pub fn apply(p:&Profile,preview:bool,wait:bool)->Res<String>{
    let m=model();
    if !supported(&m){return Err("Unsupported hardware; no profile applied".into());}
    if wait{thread::sleep(Duration::from_secs(4));}
    if p.mode=="off" || p.brightness==0 {
        let mut led=sys_led(&m);if wait{for _ in 0..20{if led.is_some(){break;}thread::sleep(Duration::from_secs(1));led=sys_led(&m);}}
        let led=led.ok_or("No supported LED driver")?;
        brightness_at(&led,0)?;
        return Ok("Driver brightness restored to off".into());
    }
    let mut d=device(&m);
    if wait{for _ in 0..20{if d.is_ok(){break;}thread::sleep(Duration::from_secs(1));d=device(&m);}}
    let d=d?;
    if !p.animated() {
        let c=choose_color(&p.color)?;
        d.send(&protocol::effect(&p.mode,c,&p.speed,&p.direction)?)?;
        d.send(&[protocol::hardware_brightness(p.brightness)?])?;
        return Ok(format!("Applied {} profile; physical readback unavailable",p.mode));
    }
    if !d.supports_zones(){return Err("No verified 0x5A direct four-zone channel; custom effect unavailable".into());}
    let mut scene=Scene::new(p)?;
    let mut rng=Rng::new()?;let mut c=choose_color(&p.color)?;let mut lap=0; let mut next=if p.color=="random"{rng.color()}else{c};
    d.send(&[protocol::hardware_brightness(p.brightness)?])?;
    // Host frames use only the documented volatile four-zone RGB packet, never
    // repeatedly send the Aura commit/apply or any persistent configuration packet.
    let start=Instant::now();
    loop {
        let ms=start.elapsed().as_millis() as u64;
        if preview&&ms>=8000 {return Ok("8-second preview finished. Save/activate the profile to run continuously.".into());}
        let frame=match p.mode.as_str(){
            "starlight"=>scene.frame(ms),
            "strobe"=>{let period=p.strobe_period();let cycle=ms/period;if cycle!=lap{lap=cycle;if p.color=="random"{c=rng.color();}}strobe_frame(ms,period,c)},
            "wave"=>{let period=p.period();let cycle=ms/period;if cycle!=lap{lap=cycle;c=next;if p.color=="random"{next=rng.color();}}wave_frame(ms,period,c,next,p.direction=="left")},
            "scanner"=>{let period=p.period();let cycle=ms/(period*6);if cycle!=lap{lap=cycle;if p.color=="random"{c=rng.color();}}scanner_frame(ms,period,c,p.direction=="left")},
            _=>{let new_lap=ms/(p.period()*4);if new_lap!=lap{lap=new_lap;if p.color=="random"{c=rng.color();}}comet_frame(ms,p.period(),c,p.direction=="left")}
        };
        d.send(&[protocol::zone_frame(frame)])?;
        thread::sleep(Duration::from_millis(75)); // protocol adds 50ms; <=8Hz
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn speed_range(){let p=|s|Profile::parse(&format!("comet random {s} right 33")).unwrap().period();assert_eq!([p("slow"),p("medium"),p("fast")],[4400,1400,425]);}
    #[test]fn strobe_hard_on_off(){let c=[23,45,67];assert_eq!(strobe_frame(0,500,c),[c;4]);assert_eq!(strobe_frame(249,500,c),[c;4]);assert_eq!(strobe_frame(250,500,c),[[0;3];4]);assert_eq!(strobe_frame(500,500,c),[c;4]);}
    #[test]fn wave_and_scanner(){let c=[255,0,0];let w=wave_frame(0,1400,c,c,false);assert_ne!(w[1],w[3]);assert_ne!(w,wave_frame(350,1400,c,c,false));assert_eq!(scanner_frame(0,425,c,false)[0],c);assert_eq!(scanner_frame(1275,425,c,false)[3],c);assert_eq!(scanner_frame(2550,425,c,false)[0],c);}
    #[test]fn strict_profile(){for bad in ["static #abc medium right 50","static #ffffff medium right 101","shell #ffffff slow right 30","static #fffFFF ; echo 30","static #ffffff slow right 50 extra","static #ffffff slow right -1"]{assert!(Profile::parse(bad).is_err());}let p=Profile::parse("starlight random medium right 33").unwrap();assert!(p.animated());assert_eq!(p.encode(),"starlight random medium right 33");}
    #[test]fn comet_moves(){let a=comet_frame(0,1000,[255,0,0],false);let b=comet_frame(1000,1000,[255,0,0],false);assert_eq!(a[0][0],255);assert_eq!(b[1][0],255);assert_ne!(a,b);}
    #[test]fn independent_stars(){let p=Profile::parse("starlight #102030 slow left 33").unwrap();let mut s=Scene::new(&p).unwrap();for (i,star) in s.stars.iter_mut().enumerate(){star.start=i as u64*500;star.duration=2200;}let a=s.frame(0);let b=s.frame(1800);assert_ne!(a,b);assert!(b.iter().all(|c|c[0]<=16&&c[1]<=32&&c[2]<=48));}
}
