use std::{env,fs,process::{Command,Stdio},thread,time::Duration};
#[cfg(windows)] use std::os::windows::process::CommandExt;
fn main(){let args=env::args().skip(1).collect::<Vec<_>>();let mode=args.first().map(String::as_str).unwrap_or("success");
 if mode=="child"{fs::write("child-pid.txt",std::process::id().to_string()).unwrap();loop{thread::sleep(Duration::from_millis(100));fs::write("heartbeat.txt","alive").unwrap();}}
 println!("\x1b[32mGenerated helper 東京\x1b[0m");eprintln!("\x1b]0;hidden-title\x07stderr fixture");fs::write("received-args.txt",args.iter().map(|s|format!("{s}\n")).collect::<String>()).unwrap();
 if mode=="slow"{let mut cmd=Command::new(env::current_exe().unwrap());cmd.arg("child").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());#[cfg(windows)]cmd.creation_flags(0x08000000);let _child=cmd.spawn().unwrap();for _ in 0..600{println!("waiting");thread::sleep(Duration::from_millis(100));}return;}
 fs::write("existing.txt","modified existing file; exclude").unwrap();if fs::metadata("old-move.wav").is_ok(){fs::rename("old-move.wav","renamed-existing.wav").unwrap();}if mode=="fail"{fs::write("failed-output.txt","retained").unwrap();std::process::exit(7);}
 if mode=="no-output"{println!("No new output");return;} let folder=if mode=="success-next"{"Next Album"}else{"New Album"}; fs::create_dir_all(format!("{folder}/empty")).unwrap();fs::copy("seed.wav",format!("{folder}/track.wav")).unwrap();fs::write(format!("{folder}/cover.txt"),"new sidecar").unwrap();println!("{}END", "bounded-log-".repeat(4000));
}
