use crate::wire::DecodeError;
use crate::*;
use solene_core::{FilePickerId, FrameId, RequestId, ViewId};

const REQUEST: RequestId = RequestId::new(7);
const VIEW: ViewId = ViewId::new(9);

fn encoded(command: &EngineCommand) -> Vec<u8> {
    let mut bytes = Vec::new();
    command.encode(&mut bytes);
    bytes
}

fn mouse() -> EngineCommand {
    EngineCommand::MouseInput {
        request_id: REQUEST,
        view_id: VIEW,
        event: MouseInput {
            event_type: MouseEventType::Wheel,
            x: 12.5,
            y: -3.0,
            button: MouseButton::Secondary,
            buttons: MouseButtons {
                primary: true,
                forward: true,
                ..Default::default()
            },
            modifiers: KeyModifiers {
                shift: true,
                ..Default::default()
            },
            click_count: 2,
            wheel_delta_x: 0.0,
            wheel_delta_y: 40.0,
            wheel_precision: WheelPrecision::Precise,
            scroll_phase: ScrollGesturePhase::Momentum,
            pointer_type: PointerType::Touch,
        },
    }
}

fn samples() -> Vec<EngineCommand> {
    vec![
        mouse(),
        EngineCommand::CreateView {
            request_id: REQUEST,
            options: CreateViewOptions {
                url: "https://例え.test/".to_string(),
                viewport: ViewportSize::new(800, 600, 1.5),
                private: true,
                opener: Some(VIEW),
                state: None,
            },
        },
        EngineCommand::TextInput {
            request_id: REQUEST,
            view_id: VIEW,
            event: TextInputEvent::Commit {
                text: "é".to_string(),
                replacement_start: -1,
                replacement_length: 2,
            },
        },
        EngineCommand::AnswerFilePicker {
            request_id: REQUEST,
            picker_id: FilePickerId::new(3),
            paths: vec!["/a".to_string(), String::new()],
        },
        EngineCommand::ConfigurePresentationGpu {
            request_id: REQUEST,
            render_node: Some((226, 128)),
            modifiers: vec![0, u64::MAX],
            enable: true,
        },
        EngineCommand::SyncDownloads {
            request_id: REQUEST,
        },
    ]
}

#[test]
fn commands_survive_a_round_trip() {
    for command in samples() {
        assert_eq!(EngineCommand::decode(&encoded(&command)), Ok(command));
    }
}

#[test]
fn wire_form_is_fixed() {
    let command = EngineCommand::Traverse {
        request_id: RequestId::new(0x0102),
        view_id: VIEW,
        delta: -2,
    };
    let bytes = encoded(&command);
    assert_eq!(bytes[2..10], [2, 1, 0, 0, 0, 0, 0, 0]);
    assert_eq!(bytes[10..18], [9, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(bytes[18..], [0xfe, 0xff, 0xff, 0xff]);
}

#[test]
fn every_cut_and_extra_byte_is_rejected() {
    for command in samples() {
        let mut bytes = encoded(&command);
        for length in 0..bytes.len() {
            let result = EngineCommand::decode(&bytes[..length]);
            assert_eq!(result, Err(DecodeError::Truncated), "{command:?} {length}");
        }
        bytes.push(0);
        let result = EngineCommand::decode(&bytes);
        assert_eq!(result, Err(DecodeError::TrailingBytes(1)));
    }
}

#[test]
fn bad_values_are_rejected() {
    let unknown = |bytes: &[u8], name: &str| match EngineCommand::decode(bytes) {
        Err(DecodeError::UnknownTag { what, .. }) => assert_eq!(what, name),
        other => panic!("{name}: {other:?}"),
    };
    unknown(&[0xff, 0xff], "EngineCommand");
    let bytes = encoded(&mouse());
    let with = |offset: usize, value: u8| {
        let mut bytes = bytes.clone();
        bytes[offset] = value;
        bytes
    };
    // Tag, request and view take 18 bytes; then type, x, y, button, buttons, modifiers.
    unknown(&with(18, 6), "MouseEventType");
    unknown(&with(27, 6), "MouseButton");
    unknown(&with(28, 32), "MouseButtons");
    unknown(&with(29, 32), "KeyModifiers");

    let mut text = encoded(&EngineCommand::SetClipboardText {
        request_id: REQUEST,
        text: "abc".to_string(),
    });
    *text.last_mut().unwrap() = 0xff;
    assert_eq!(EngineCommand::decode(&text), Err(DecodeError::InvalidUtf8));
}

#[test]
fn absurd_lengths_do_not_allocate() {
    let mut bytes = encoded(&EngineCommand::AnswerFilePicker {
        request_id: REQUEST,
        picker_id: FilePickerId::new(3),
        paths: Vec::new(),
    });
    let count = bytes.len() - 4;
    bytes[count..].copy_from_slice(&u32::MAX.to_le_bytes());
    let result = EngineCommand::decode(&bytes);
    assert_eq!(result, Err(DecodeError::ListTooLong(u32::MAX as usize)));
    bytes[count..].copy_from_slice(&9_999u32.to_le_bytes());
    assert_eq!(EngineCommand::decode(&bytes), Err(DecodeError::Truncated));
}

fn frame_ready() -> EngineEvent {
    EngineEvent::FrameReady {
        view_id: VIEW,
        frame_id: FrameId::new(4),
        frame: FrameData::Cpu(CpuFrame {
            width: 1,
            height: 1,
            stride: 4,
            format: PixelFormat::Bgrx8888,
            pixels: vec![1, 2, 3, 4],
        }),
    }
}

#[test]
fn events_answer_which_view_and_request_they_belong_to() {
    let popup = EngineEvent::PopupRequested {
        popup_id: RequestId::new(1),
        opener: Some(VIEW),
        url: String::new(),
        activate: true,
        is_popup: false,
        trusted: false,
    };
    assert_eq!((popup.view_id(), popup.request_id()), (Some(VIEW), None));
    let picker = EngineEvent::FilePickerRequested(FilePickerRequest {
        picker_id: FilePickerId::new(1),
        view_id: VIEW,
        allow_multiple: false,
        accepted_types: String::new(),
    });
    assert_eq!(picker.view_id(), Some(VIEW));
    let reply = EngineEvent::Reply {
        request_id: REQUEST,
        reply: Err(EngineError::Closed),
    };
    assert_eq!((reply.view_id(), reply.request_id()), (None, Some(REQUEST)));
    let list = EngineCommand::ExtensionsList {
        request_id: REQUEST,
        view_id: None,
    };
    assert_eq!((list.view_id(), list.request_id()), (None, Some(REQUEST)));
    assert_eq!(mouse().view_id(), Some(VIEW));
}

#[test]
fn only_events_with_attachments_refuse_a_copy() {
    assert!(frame_ready().try_clone().is_none());
    let event = EngineEvent::TitleChanged {
        view_id: VIEW,
        title: "Title".to_string(),
    };
    let copy = event.try_clone().unwrap();
    assert_eq!(format!("{event:?}"), format!("{copy:?}"));
}

#[test]
fn pixels_stay_out_of_the_message() {
    let mut bytes = Vec::new();
    frame_ready().encode(&mut bytes);
    let Ok(EngineEvent::FrameReady {
        frame: FrameData::Cpu(frame),
        ..
    }) = EngineEvent::decode(&bytes)
    else {
        panic!("not a CPU frame");
    };
    assert_eq!((frame.width, frame.stride), (1, 4));
    assert!(frame.pixels.is_empty());
}

/// Prints what one mouse event costs on its way to the engine:
/// `cargo test --release -p solene-engine cost_of -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn cost_of_a_mouse_event() {
    const ROUNDS: u32 = 5_000_000;
    let command = mouse();
    let mut bytes = Vec::new();
    let start = std::time::Instant::now();
    for _ in 0..ROUNDS {
        bytes.clear();
        std::hint::black_box(&command).encode(&mut bytes);
        std::hint::black_box(EngineCommand::decode(std::hint::black_box(&bytes))).unwrap();
    }
    println!("encode and decode: {:?}", start.elapsed() / ROUNDS);
}
