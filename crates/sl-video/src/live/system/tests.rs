//! What each system's devices are read from, as `ffmpeg` and Linux write it,
//! and what `ffmpeg` is told. Texts only: no device is touched.

use super::*;

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_owned).collect()
}

fn device(name: &str, place: &str, opened_by: &str) -> Device {
    Device { way: Way::Plugged, name: name.to_owned(), place: place.to_owned(), opened_by: opened_by.to_owned() }
}

fn wanted(name: &str, place: &str) -> Wanted {
    Wanted { way: Way::Plugged, name: name.to_owned(), place: place.to_owned(), size: None }
}

#[test]
fn directshow_says_what_each_device_gives() {
    let said = lines(
        r#"[dshow @ 000001d2] "USB Video" (video)
[dshow @ 000001d2]   Alternative name "@device_pnp_\\?\usb#vid_534d&pid_2109&mi_00#7&1#{65e8}\global"
[dshow @ 000001d2] "OBS Virtual Camera" (none)
[dshow @ 000001d2]   Alternative name "@device_sw_{860BB310}\{A3FCE0F5}"
[dshow @ 000001d2] "Micro (USB : Audio)" (audio)
[dshow @ 000001d2]   Alternative name "@device_cm_{33D9A762}\wave_{1}"
[in#0 @ 000001d2] Error opening input: Immediate exit requested
Error opening input file dummy."#,
    );
    let usb = r"@device_pnp_\\?\usb#vid_534d&pid_2109&mi_00#7&1#{65e8}\global";
    let obs = r"@device_sw_{860BB310}\{A3FCE0F5}";
    assert_eq!(directshow_devices(&said), [device("USB Video", usb, usb), device("OBS Virtual Camera", obs, obs)]);
}

#[test]
fn an_older_ffmpeg_lists_the_cameras_under_a_title() {
    let said = lines(
        r#"[dshow @ 0044] DirectShow video devices (some may be both video and audio devices)
[dshow @ 0044]  "Caméra : salon"
[dshow @ 0044] DirectShow audio devices
[dshow @ 0044]  "Microphone"
[dshow @ 0044]     Alternative name "@device_cm_{33D9A762}\wave_{1}""#,
    );
    // No place was said: its name opens it, without what would end it.
    assert_eq!(directshow_devices(&said), [device("Caméra : salon", "", "Caméra _ salon")]);
}

#[test]
fn the_mac_s_screens_and_microphones_are_not_cameras() {
    let said = lines(
        "[AVFoundation indev @ 0x7f9] AVFoundation video devices:
[AVFoundation indev @ 0x7f9] [0] FaceTime HD Camera
[AVFoundation indev @ 0x7f9] [1] USB Video
[AVFoundation indev @ 0x7f9] [2] Capture screen 0
[AVFoundation indev @ 0x7f9] AVFoundation audio devices:
[AVFoundation indev @ 0x7f9] [0] MacBook Pro Microphone
[in#0 @ 0x7f8] Error opening input: Input/output error",
    );
    assert_eq!(avfoundation_devices(&said), [device("FaceTime HD Camera", "", "0"), device("USB Video", "", "1")]);
}

#[test]
fn odd_texts_give_no_device() {
    for text in ["", "[", "[]", "\"", "[dshow @ 1] \"", "Alternative name \"x\"", "[x] [y] z", "AVFoundation video devices:\n[a] b\n[] c"] {
        assert!(directshow_devices(&lines(text)).is_empty(), "{text}");
        assert!(avfoundation_devices(&lines(text)).is_empty(), "{text}");
    }
}

/// A device folder as Linux makes them: its name, its index, its driver and
/// its USB port.
#[cfg(unix)]
fn linux(root: &Path, number: u32, name: &str, index: u32, plugged: Option<(&str, &str)>) {
    let folder = root.join(format!("list/video{number}"));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("name"), format!("{name}\n")).unwrap();
    std::fs::write(folder.join("index"), format!("{index}\n")).unwrap();
    if let Some((driver, port)) = plugged {
        let (drivers, port) = (root.join("drivers").join(driver), root.join("usb1").join(port));
        std::fs::create_dir_all(&drivers).unwrap();
        std::fs::create_dir_all(&port).unwrap();
        if !port.join("driver").exists() {
            std::os::unix::fs::symlink(&drivers, port.join("driver")).unwrap();
        }
        std::os::unix::fs::symlink(&port, folder.join("device")).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn linux_lists_each_camera_once_in_the_order_of_their_numbers() {
    let root = tempfile::tempdir().unwrap();
    linux(root.path(), 10, "Caméra du téléphone", 0, None);
    linux(root.path(), 2, "HD Webcam", 0, Some(("uvcvideo", "1-4:1.0")));
    linux(root.path(), 3, "HD Webcam", 1, Some(("uvcvideo", "1-4:1.0")));
    // A card with two inputs: both are cameras.
    linux(root.path(), 4, "Carte SDI", 0, Some(("carte", "0000:03:00.0")));
    linux(root.path(), 5, "Carte SDI", 1, Some(("carte", "0000:03:00.0")));
    std::fs::create_dir_all(root.path().join("list/v4l-subdev0")).unwrap();
    let expected = [
        device("HD Webcam", "1-4:1.0", "/dev/video2"),
        device("Carte SDI", "0000:03:00.0", "/dev/video4"),
        device("Carte SDI", "0000:03:00.0", "/dev/video5"),
        device("Caméra du téléphone", "", "/dev/video10"),
    ];
    assert_eq!(linux_devices(&root.path().join("list")), expected);
    assert!(linux_devices(&root.path().join("nowhere")).is_empty());
}

#[test]
fn a_device_is_found_by_its_name_then_by_its_place() {
    let two = || vec![device("USB Video", "1-1", "/dev/video0"), device("USB Video", "1-2", "/dev/video2"), device("Webcam", "1-3", "/dev/video4")];
    assert_eq!(pick(two(), &wanted("USB Video", "1-2")).unwrap().opened_by, "/dev/video2");
    assert_eq!(pick(two(), &wanted("USB Video", "ailleurs")).unwrap().opened_by, "/dev/video0", "plugged in elsewhere");
    assert_eq!(pick(two(), &wanted("Autre", "1-1")), None, "another camera is never opened in its place");
}

fn told(system: System, device: &Device, attempt: usize, size: Option<(u32, u32)>) -> String {
    let args = system.input(device, system.attempts()[attempt], size);
    let args: Vec<_> = args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
    let from = args.iter().position(|a| a == "-f").unwrap();
    args[from..].join(" ")
}

#[test]
fn each_system_is_asked_for_the_best_first_then_for_less() {
    let camera = device("Webcam", "1-3", "/dev/video4");
    assert_eq!(told(System::Linux, &camera, 0, None), "-f v4l2 -input_format mjpeg -video_size 1280x720 -framerate 30 -i /dev/video4");
    assert_eq!(told(System::Linux, &camera, 2, Some((1920, 1080))), "-f v4l2 -i /dev/video4");
    let usb = device("USB Video", "@device_pnp_1", "@device_pnp_1");
    assert_eq!(told(System::Windows, &usb, 0, Some((1920, 1080))), "-f dshow -rtbufsize 128M -vcodec mjpeg -video_size 1920x1080 -framerate 30 -i video=@device_pnp_1");
    assert_eq!(told(System::Windows, &usb, 3, None), "-f dshow -rtbufsize 128M -i video=@device_pnp_1");
    let mac = device("FaceTime HD Camera", "", "0");
    assert_eq!(told(System::Mac, &mac, 0, None), "-f avfoundation -video_size 1280x720 -framerate 30 -i 0:none");
    assert_eq!(told(System::Mac, &mac, 1, None), "-f avfoundation -framerate 30 -i 0:none");
    for system in [System::Linux, System::Windows, System::Mac] {
        assert_eq!(system.attempts().last(), Some(&AS_IT_IS), "in the end, whatever the device gives");
    }
}

#[test]
fn what_went_wrong_is_said_in_french() {
    let said = |text: &str| reason(&lines(text));
    assert_eq!(said("[video4linux2,v4l2 @ 0x1] ioctl(VIDIOC_STREAMON): Device or resource busy"), "déjà utilisée par un autre logiciel");
    assert_eq!(said("[dshow @ 1] Could not run graph (sometimes caused by a device already in use by other application)"), "déjà utilisée par un autre logiciel");
    assert_eq!(said("[in#0 @ 1] Error opening input: Permission denied"), "accès refusé par le système");
    assert_eq!(said("[dshow @ 1] Quelque chose d'inconnu"), "Quelque chose d'inconnu");
    assert!(!said("").is_empty());
}
