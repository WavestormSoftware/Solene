// Generated from bridge/protocol.schema by `cargo xtask protocol`. Do not edit.

#include "protocol.h"
#include "wire.h"

namespace solene::wire {

template<>
struct Wire<protocol::ViewportSize> {
    static constexpr size_t min_size = Wire<u32>::min_size + Wire<u32>::min_size + Wire<f32>::min_size;
    static void write(Writer& writer, protocol::ViewportSize const& value)
    {
        writer.write(value.width);
        writer.write(value.height);
        writer.write(value.scale);
    }
    static protocol::ViewportSize read(Reader& reader)
    {
        protocol::ViewportSize value;
        value.width = reader.read<u32>();
        value.height = reader.read<u32>();
        value.scale = reader.read<f32>();
        return value;
    }
};

template<>
struct Wire<protocol::PixelFormat> : EnumWire<protocol::PixelFormat, 4> { };

template<>
struct Wire<protocol::CpuFrame> {
    static constexpr size_t min_size = Wire<u32>::min_size + Wire<u32>::min_size + Wire<u32>::min_size + Wire<protocol::PixelFormat>::min_size;
    static void write(Writer& writer, protocol::CpuFrame const& value)
    {
        writer.write(value.width);
        writer.write(value.height);
        writer.write(value.stride);
        writer.write(value.format);
    }
    static protocol::CpuFrame read(Reader& reader)
    {
        protocol::CpuFrame value;
        value.width = reader.read<u32>();
        value.height = reader.read<u32>();
        value.stride = reader.read<u32>();
        value.format = reader.read<protocol::PixelFormat>();
        return value;
    }
};

template<>
struct Wire<protocol::DmaBufPlane> {
    static constexpr size_t min_size = Wire<u32>::min_size + Wire<u32>::min_size + Wire<u32>::min_size;
    static void write(Writer& writer, protocol::DmaBufPlane const& value)
    {
        writer.write(value.object_index);
        writer.write(value.offset);
        writer.write(value.pitch);
    }
    static protocol::DmaBufPlane read(Reader& reader)
    {
        protocol::DmaBufPlane value;
        value.object_index = reader.read<u32>();
        value.offset = reader.read<u32>();
        value.pitch = reader.read<u32>();
        return value;
    }
};

template<>
struct Wire<protocol::DmaBufFrame> {
    static constexpr size_t min_size = Wire<u32>::min_size + Wire<u32>::min_size + Wire<u32>::min_size + Wire<u32>::min_size + Wire<u32>::min_size + Wire<u64>::min_size + Wire<Vector<protocol::DmaBufPlane>>::min_size;
    static void write(Writer& writer, protocol::DmaBufFrame const& value)
    {
        writer.write(value.width);
        writer.write(value.height);
        writer.write(value.painted_width);
        writer.write(value.painted_height);
        writer.write(value.drm_format);
        writer.write(value.modifier);
        writer.write(value.planes);
    }
    static protocol::DmaBufFrame read(Reader& reader)
    {
        protocol::DmaBufFrame value;
        value.width = reader.read<u32>();
        value.height = reader.read<u32>();
        value.painted_width = reader.read<u32>();
        value.painted_height = reader.read<u32>();
        value.drm_format = reader.read<u32>();
        value.modifier = reader.read<u64>();
        value.planes = reader.read<Vector<protocol::DmaBufPlane>>();
        return value;
    }
};

template<>
struct Wire<protocol::FrameData::Cpu> : WrapperWire<protocol::FrameData::Cpu, protocol::CpuFrame> { };

template<>
struct Wire<protocol::FrameData::DmaBuf> : WrapperWire<protocol::FrameData::DmaBuf, protocol::DmaBufFrame> { };

template<>
struct Wire<protocol::FrameData> {
    static constexpr size_t min_size = 1;
    static void write(Writer& writer, protocol::FrameData const& value) { write_variant<u8>(writer, value.value); }
    static protocol::FrameData read(Reader& reader) { return { read_variant<u8, decltype(protocol::FrameData::value)>(reader) }; }
};

template<>
struct Wire<protocol::EngineError::NotRunning> : EmptyWire<protocol::EngineError::NotRunning> { };

template<>
struct Wire<protocol::EngineError::Closed> : EmptyWire<protocol::EngineError::Closed> { };

template<>
struct Wire<protocol::EngineError::InvalidView> : WrapperWire<protocol::EngineError::InvalidView, u64> { };

template<>
struct Wire<protocol::EngineError::InvalidRequest> : WrapperWire<protocol::EngineError::InvalidRequest, u64> { };

template<>
struct Wire<protocol::EngineError::Unsupported> : WrapperWire<protocol::EngineError::Unsupported, String> { };

template<>
struct Wire<protocol::EngineError::Backend> : WrapperWire<protocol::EngineError::Backend, String> { };

template<>
struct Wire<protocol::EngineError> {
    static constexpr size_t min_size = 1;
    static void write(Writer& writer, protocol::EngineError const& value) { write_variant<u8>(writer, value.value); }
    static protocol::EngineError read(Reader& reader) { return { read_variant<u8, decltype(protocol::EngineError::value)>(reader) }; }
};

template<>
struct Wire<protocol::KeyModifiers> : FlagsWire<protocol::KeyModifiers, 31> { };

template<>
struct Wire<protocol::MouseEventType> : EnumWire<protocol::MouseEventType, 6> { };

template<>
struct Wire<protocol::MouseButton> : EnumWire<protocol::MouseButton, 6> { };

template<>
struct Wire<protocol::MouseButtons> : FlagsWire<protocol::MouseButtons, 31> { };

template<>
struct Wire<protocol::WheelPrecision> : EnumWire<protocol::WheelPrecision, 2> { };

template<>
struct Wire<protocol::ScrollGesturePhase> : EnumWire<protocol::ScrollGesturePhase, 4> { };

template<>
struct Wire<protocol::PointerType> : EnumWire<protocol::PointerType, 3> { };

template<>
struct Wire<protocol::MouseInput> {
    static constexpr size_t min_size = Wire<protocol::MouseEventType>::min_size + Wire<f32>::min_size + Wire<f32>::min_size + Wire<protocol::MouseButton>::min_size + Wire<protocol::MouseButtons>::min_size + Wire<protocol::KeyModifiers>::min_size + Wire<i32>::min_size + Wire<f32>::min_size + Wire<f32>::min_size + Wire<protocol::WheelPrecision>::min_size + Wire<protocol::ScrollGesturePhase>::min_size + Wire<protocol::PointerType>::min_size;
    static void write(Writer& writer, protocol::MouseInput const& value)
    {
        writer.write(value.event_type);
        writer.write(value.x);
        writer.write(value.y);
        writer.write(value.button);
        writer.write(value.buttons);
        writer.write(value.modifiers);
        writer.write(value.click_count);
        writer.write(value.wheel_delta_x);
        writer.write(value.wheel_delta_y);
        writer.write(value.wheel_precision);
        writer.write(value.scroll_phase);
        writer.write(value.pointer_type);
    }
    static protocol::MouseInput read(Reader& reader)
    {
        protocol::MouseInput value;
        value.event_type = reader.read<protocol::MouseEventType>();
        value.x = reader.read<f32>();
        value.y = reader.read<f32>();
        value.button = reader.read<protocol::MouseButton>();
        value.buttons = reader.read<protocol::MouseButtons>();
        value.modifiers = reader.read<protocol::KeyModifiers>();
        value.click_count = reader.read<i32>();
        value.wheel_delta_x = reader.read<f32>();
        value.wheel_delta_y = reader.read<f32>();
        value.wheel_precision = reader.read<protocol::WheelPrecision>();
        value.scroll_phase = reader.read<protocol::ScrollGesturePhase>();
        value.pointer_type = reader.read<protocol::PointerType>();
        return value;
    }
};

template<>
struct Wire<protocol::KeyEventType> : EnumWire<protocol::KeyEventType, 2> { };

template<>
struct Wire<protocol::KeyInput> {
    static constexpr size_t min_size = Wire<protocol::KeyEventType>::min_size + Wire<protocol::KeyModifiers>::min_size + Wire<u32>::min_size + Wire<u32>::min_size + Wire<u32>::min_size + Wire<u32>::min_size + Wire<bool>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::KeyInput const& value)
    {
        writer.write(value.event_type);
        writer.write(value.modifiers);
        writer.write(value.key_code);
        writer.write(value.physical_key);
        writer.write(value.unmodified_key);
        writer.write(value.code_point);
        writer.write(value.repeat);
        writer.write(value.should_insert_text);
    }
    static protocol::KeyInput read(Reader& reader)
    {
        protocol::KeyInput value;
        value.event_type = reader.read<protocol::KeyEventType>();
        value.modifiers = reader.read<protocol::KeyModifiers>();
        value.key_code = reader.read<u32>();
        value.physical_key = reader.read<u32>();
        value.unmodified_key = reader.read<u32>();
        value.code_point = reader.read<u32>();
        value.repeat = reader.read<bool>();
        value.should_insert_text = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::TextInputEvent::SetMarked> : WrapperWire<protocol::TextInputEvent::SetMarked, String> { };

template<>
struct Wire<protocol::TextInputEvent::Commit> {
    static constexpr size_t min_size = Wire<String>::min_size + Wire<i32>::min_size + Wire<i32>::min_size;
    static void write(Writer& writer, protocol::TextInputEvent::Commit const& value)
    {
        writer.write(value.text);
        writer.write(value.replacement_start);
        writer.write(value.replacement_length);
    }
    static protocol::TextInputEvent::Commit read(Reader& reader)
    {
        protocol::TextInputEvent::Commit value;
        value.text = reader.read<String>();
        value.replacement_start = reader.read<i32>();
        value.replacement_length = reader.read<i32>();
        return value;
    }
};

template<>
struct Wire<protocol::TextInputEvent::Unmark> : EmptyWire<protocol::TextInputEvent::Unmark> { };

template<>
struct Wire<protocol::TextInputEvent> {
    static constexpr size_t min_size = 1;
    static void write(Writer& writer, protocol::TextInputEvent const& value) { write_variant<u8>(writer, value.value); }
    static protocol::TextInputEvent read(Reader& reader) { return { read_variant<u8, decltype(protocol::TextInputEvent::value)>(reader) }; }
};

template<>
struct Wire<protocol::CursorShape> : EnumWire<protocol::CursorShape, 24> { };

template<>
struct Wire<protocol::InputMode> : EnumWire<protocol::InputMode, 8> { };

template<>
struct Wire<protocol::InputMethodState> {
    static constexpr size_t min_size = Wire<bool>::min_size + Wire<bool>::min_size + Wire<i32>::min_size + Wire<i32>::min_size + Wire<Optional<Array<f32, 4>>>::min_size + Wire<protocol::InputMode>::min_size + Wire<String>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::InputMethodState const& value)
    {
        writer.write(value.enabled);
        writer.write(value.sensitive);
        writer.write(value.cursor_position);
        writer.write(value.anchor_position);
        writer.write(value.caret_rect);
        writer.write(value.input_mode);
        writer.write(value.text_before_cursor);
        writer.write(value.text_after_cursor);
    }
    static protocol::InputMethodState read(Reader& reader)
    {
        protocol::InputMethodState value;
        value.enabled = reader.read<bool>();
        value.sensitive = reader.read<bool>();
        value.cursor_position = reader.read<i32>();
        value.anchor_position = reader.read<i32>();
        value.caret_rect = reader.read<Optional<Array<f32, 4>>>();
        value.input_mode = reader.read<protocol::InputMode>();
        value.text_before_cursor = reader.read<String>();
        value.text_after_cursor = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::DialogKind> : EnumWire<protocol::DialogKind, 4> { };

template<>
struct Wire<protocol::ContextMenuKind> : EnumWire<protocol::ContextMenuKind, 4> { };

template<>
struct Wire<protocol::ContextMenuRequested> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<protocol::ContextMenuKind>::min_size + Wire<i32>::min_size + Wire<i32>::min_size + Wire<bool>::min_size + Wire<Optional<String>>::min_size + Wire<Optional<String>>::min_size + Wire<Optional<String>>::min_size + Wire<bool>::min_size + Wire<Optional<String>>::min_size + Wire<bool>::min_size + Wire<Optional<String>>::min_size;
    static void write(Writer& writer, protocol::ContextMenuRequested const& value)
    {
        writer.write(value.view_id);
        writer.write(value.kind);
        writer.write(value.x);
        writer.write(value.y);
        writer.write(value.is_editable);
        writer.write(value.link_url);
        writer.write(value.page_url);
        writer.write(value.selected_text);
        writer.write(value.image_can_be_copied);
        writer.write(value.image_mime_type);
        writer.write(value.has_media);
        writer.write(value.extension_menus_json);
    }
    static protocol::ContextMenuRequested read(Reader& reader)
    {
        protocol::ContextMenuRequested value;
        value.view_id = reader.read<u64>();
        value.kind = reader.read<protocol::ContextMenuKind>();
        value.x = reader.read<i32>();
        value.y = reader.read<i32>();
        value.is_editable = reader.read<bool>();
        value.link_url = reader.read<Optional<String>>();
        value.page_url = reader.read<Optional<String>>();
        value.selected_text = reader.read<Optional<String>>();
        value.image_can_be_copied = reader.read<bool>();
        value.image_mime_type = reader.read<Optional<String>>();
        value.has_media = reader.read<bool>();
        value.extension_menus_json = reader.read<Optional<String>>();
        return value;
    }
};

template<>
struct Wire<protocol::ContextMenuAction> : EnumWire<protocol::ContextMenuAction, 9> { };

template<>
struct Wire<protocol::PermissionKind> : EnumWire<protocol::PermissionKind, 4> { };

template<>
struct Wire<protocol::PermissionPromptKind> : EnumWire<protocol::PermissionPromptKind, 2> { };

template<>
struct Wire<protocol::PermissionOutcome> : EnumWire<protocol::PermissionOutcome, 6> { };

template<>
struct Wire<protocol::PermissionRequest> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<protocol::PermissionKind>::min_size + Wire<protocol::PermissionPromptKind>::min_size + Wire<bool>::min_size + Wire<bool>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::PermissionRequest const& value)
    {
        writer.write(value.permission_id);
        writer.write(value.view_id);
        writer.write(value.permission);
        writer.write(value.kind);
        writer.write(value.is_file);
        writer.write(value.show_os_hint);
        writer.write(value.origin);
    }
    static protocol::PermissionRequest read(Reader& reader)
    {
        protocol::PermissionRequest value;
        value.permission_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.permission = reader.read<protocol::PermissionKind>();
        value.kind = reader.read<protocol::PermissionPromptKind>();
        value.is_file = reader.read<bool>();
        value.show_os_hint = reader.read<bool>();
        value.origin = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::AuthenticationRequest> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<String>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::AuthenticationRequest const& value)
    {
        writer.write(value.auth_id);
        writer.write(value.view_id);
        writer.write(value.url);
        writer.write(value.navigates_top_level);
    }
    static protocol::AuthenticationRequest read(Reader& reader)
    {
        protocol::AuthenticationRequest value;
        value.auth_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.url = reader.read<String>();
        value.navigates_top_level = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::FilePickerRequest> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<bool>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::FilePickerRequest const& value)
    {
        writer.write(value.picker_id);
        writer.write(value.view_id);
        writer.write(value.allow_multiple);
        writer.write(value.accepted_types);
    }
    static protocol::FilePickerRequest read(Reader& reader)
    {
        protocol::FilePickerRequest value;
        value.picker_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.allow_multiple = reader.read<bool>();
        value.accepted_types = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::DownloadStatus> : EnumWire<protocol::DownloadStatus, 5> { };

template<>
struct Wire<protocol::DownloadChange> : EnumWire<protocol::DownloadChange, 3> { };

template<>
struct Wire<protocol::DownloadAction> : EnumWire<protocol::DownloadAction, 5> { };

template<>
struct Wire<protocol::DownloadEntry> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size + Wire<String>::min_size + Wire<protocol::DownloadStatus>::min_size + Wire<bool>::min_size + Wire<u64>::min_size + Wire<Optional<u64>>::min_size + Wire<bool>::min_size + Wire<bool>::min_size + Wire<bool>::min_size + Wire<u64>::min_size + Wire<Optional<String>>::min_size;
    static void write(Writer& writer, protocol::DownloadEntry const& value)
    {
        writer.write(value.id);
        writer.write(value.url);
        writer.write(value.destination);
        writer.write(value.status);
        writer.write(value.is_private);
        writer.write(value.downloaded_size);
        writer.write(value.total_size);
        writer.write(value.can_resume);
        writer.write(value.can_retry);
        writer.write(value.waiting_to_retry);
        writer.write(value.bytes_per_second);
        writer.write(value.error);
    }
    static protocol::DownloadEntry read(Reader& reader)
    {
        protocol::DownloadEntry value;
        value.id = reader.read<u64>();
        value.url = reader.read<String>();
        value.destination = reader.read<String>();
        value.status = reader.read<protocol::DownloadStatus>();
        value.is_private = reader.read<bool>();
        value.downloaded_size = reader.read<u64>();
        value.total_size = reader.read<Optional<u64>>();
        value.can_resume = reader.read<bool>();
        value.can_retry = reader.read<bool>();
        value.waiting_to_retry = reader.read<bool>();
        value.bytes_per_second = reader.read<u64>();
        value.error = reader.read<Optional<String>>();
        return value;
    }
};

template<>
struct Wire<protocol::HistoryEntry> {
    static constexpr size_t min_size = Wire<String>::min_size + Wire<String>::min_size + Wire<i64>::min_size + Wire<i64>::min_size;
    static void write(Writer& writer, protocol::HistoryEntry const& value)
    {
        writer.write(value.url);
        writer.write(value.title);
        writer.write(value.visit_count);
        writer.write(value.last_visited_unix);
    }
    static protocol::HistoryEntry read(Reader& reader)
    {
        protocol::HistoryEntry value;
        value.url = reader.read<String>();
        value.title = reader.read<String>();
        value.visit_count = reader.read<i64>();
        value.last_visited_unix = reader.read<i64>();
        return value;
    }
};

template<>
struct Wire<protocol::AutocompleteSource> : EnumWire<protocol::AutocompleteSource, 2> { };

template<>
struct Wire<protocol::AutocompleteEntry> {
    static constexpr size_t min_size = Wire<String>::min_size + Wire<String>::min_size + Wire<String>::min_size + Wire<protocol::AutocompleteSource>::min_size;
    static void write(Writer& writer, protocol::AutocompleteEntry const& value)
    {
        writer.write(value.url);
        writer.write(value.title);
        writer.write(value.subtitle);
        writer.write(value.source);
    }
    static protocol::AutocompleteEntry read(Reader& reader)
    {
        protocol::AutocompleteEntry value;
        value.url = reader.read<String>();
        value.title = reader.read<String>();
        value.subtitle = reader.read<String>();
        value.source = reader.read<protocol::AutocompleteSource>();
        return value;
    }
};

template<>
struct Wire<protocol::CreateViewOptions> {
    static constexpr size_t min_size = Wire<String>::min_size + Wire<protocol::ViewportSize>::min_size + Wire<bool>::min_size + Wire<Optional<u64>>::min_size + Wire<Optional<Vector<u8>>>::min_size;
    static void write(Writer& writer, protocol::CreateViewOptions const& value)
    {
        writer.write(value.url);
        writer.write(value.viewport);
        writer.write(value.private_);
        writer.write(value.opener);
        writer.write(value.state);
    }
    static protocol::CreateViewOptions read(Reader& reader)
    {
        protocol::CreateViewOptions value;
        value.url = reader.read<String>();
        value.viewport = reader.read<protocol::ViewportSize>();
        value.private_ = reader.read<bool>();
        value.opener = reader.read<Optional<u64>>();
        value.state = reader.read<Optional<Vector<u8>>>();
        return value;
    }
};

template<>
struct Wire<protocol::ScreenshotArea> : EnumWire<protocol::ScreenshotArea, 2> { };

template<>
struct Wire<protocol::PrintOptions> {
    static constexpr size_t min_size = Wire<String>::min_size + Wire<f32>::min_size + Wire<f32>::min_size + Wire<f32>::min_size + Wire<f32>::min_size + Wire<f32>::min_size + Wire<f32>::min_size + Wire<bool>::min_size + Wire<f32>::min_size + Wire<bool>::min_size + Wire<bool>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::PrintOptions const& value)
    {
        writer.write(value.path);
        writer.write(value.paper_width);
        writer.write(value.paper_height);
        writer.write(value.margin_top);
        writer.write(value.margin_right);
        writer.write(value.margin_bottom);
        writer.write(value.margin_left);
        writer.write(value.landscape);
        writer.write(value.scale);
        writer.write(value.backgrounds);
        writer.write(value.headers);
        writer.write(value.pages);
    }
    static protocol::PrintOptions read(Reader& reader)
    {
        protocol::PrintOptions value;
        value.path = reader.read<String>();
        value.paper_width = reader.read<f32>();
        value.paper_height = reader.read<f32>();
        value.margin_top = reader.read<f32>();
        value.margin_right = reader.read<f32>();
        value.margin_bottom = reader.read<f32>();
        value.margin_left = reader.read<f32>();
        value.landscape = reader.read<bool>();
        value.scale = reader.read<f32>();
        value.backgrounds = reader.read<bool>();
        value.headers = reader.read<bool>();
        value.pages = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::SelectItem> {
    static constexpr size_t min_size = Wire<u32>::min_size + Wire<String>::min_size + Wire<String>::min_size + Wire<bool>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::SelectItem const& value)
    {
        writer.write(value.id);
        writer.write(value.label);
        writer.write(value.group);
        writer.write(value.selected);
        writer.write(value.disabled);
    }
    static protocol::SelectItem read(Reader& reader)
    {
        protocol::SelectItem value;
        value.id = reader.read<u32>();
        value.label = reader.read<String>();
        value.group = reader.read<String>();
        value.selected = reader.read<bool>();
        value.disabled = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::SelectRequest> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<f32>::min_size + Wire<f32>::min_size + Wire<f32>::min_size + Wire<Vector<protocol::SelectItem>>::min_size;
    static void write(Writer& writer, protocol::SelectRequest const& value)
    {
        writer.write(value.view_id);
        writer.write(value.x);
        writer.write(value.y);
        writer.write(value.min_width);
        writer.write(value.items);
    }
    static protocol::SelectRequest read(Reader& reader)
    {
        protocol::SelectRequest value;
        value.view_id = reader.read<u64>();
        value.x = reader.read<f32>();
        value.y = reader.read<f32>();
        value.min_width = reader.read<f32>();
        value.items = reader.read<Vector<protocol::SelectItem>>();
        return value;
    }
};

template<>
struct Wire<protocol::DateInputKind> : EnumWire<protocol::DateInputKind, 5> { };

template<>
struct Wire<protocol::DateRequest> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<protocol::DateInputKind>::min_size + Wire<String>::min_size + Wire<String>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::DateRequest const& value)
    {
        writer.write(value.view_id);
        writer.write(value.kind);
        writer.write(value.value);
        writer.write(value.min);
        writer.write(value.max);
    }
    static protocol::DateRequest read(Reader& reader)
    {
        protocol::DateRequest value;
        value.view_id = reader.read<u64>();
        value.kind = reader.read<protocol::DateInputKind>();
        value.value = reader.read<String>();
        value.min = reader.read<String>();
        value.max = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::MediaCommand> : EnumWire<protocol::MediaCommand, 4> { };

template<>
struct Wire<protocol::MediaInfo> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size + Wire<String>::min_size + Wire<bool>::min_size + Wire<bool>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::MediaInfo const& value)
    {
        writer.write(value.view_id);
        writer.write(value.title);
        writer.write(value.artist);
        writer.write(value.playing);
        writer.write(value.can_previous);
        writer.write(value.can_next);
    }
    static protocol::MediaInfo read(Reader& reader)
    {
        protocol::MediaInfo value;
        value.view_id = reader.read<u64>();
        value.title = reader.read<String>();
        value.artist = reader.read<String>();
        value.playing = reader.read<bool>();
        value.can_previous = reader.read<bool>();
        value.can_next = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::Indicators> {
    static constexpr size_t min_size = Wire<bool>::min_size + Wire<bool>::min_size + Wire<bool>::min_size + Wire<bool>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::Indicators const& value)
    {
        writer.write(value.playing_audio);
        writer.write(value.muted);
        writer.write(value.camera);
        writer.write(value.microphone);
        writer.write(value.location);
    }
    static protocol::Indicators read(Reader& reader)
    {
        protocol::Indicators value;
        value.playing_audio = reader.read<bool>();
        value.muted = reader.read<bool>();
        value.camera = reader.read<bool>();
        value.microphone = reader.read<bool>();
        value.location = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::HistoryStep> {
    static constexpr size_t min_size = Wire<String>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::HistoryStep const& value)
    {
        writer.write(value.url);
        writer.write(value.title);
    }
    static protocol::HistoryStep read(Reader& reader)
    {
        protocol::HistoryStep value;
        value.url = reader.read<String>();
        value.title = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::PageNotification> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<Optional<u64>>::min_size + Wire<String>::min_size + Wire<String>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::PageNotification const& value)
    {
        writer.write(value.notification_id);
        writer.write(value.view_id);
        writer.write(value.origin);
        writer.write(value.title);
        writer.write(value.body);
    }
    static protocol::PageNotification read(Reader& reader)
    {
        protocol::PageNotification value;
        value.notification_id = reader.read<u64>();
        value.view_id = reader.read<Optional<u64>>();
        value.origin = reader.read<String>();
        value.title = reader.read<String>();
        value.body = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::ConnectionState> : EnumWire<protocol::ConnectionState, 5> { };

template<>
struct Wire<protocol::ConnectionInfo> {
    static constexpr size_t min_size = Wire<protocol::ConnectionState>::min_size + Wire<String>::min_size + Wire<String>::min_size + Wire<String>::min_size + Wire<String>::min_size + Wire<String>::min_size + Wire<i64>::min_size + Wire<i64>::min_size + Wire<String>::min_size + Wire<String>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::ConnectionInfo const& value)
    {
        writer.write(value.state);
        writer.write(value.protocol);
        writer.write(value.cipher);
        writer.write(value.http_version);
        writer.write(value.subject);
        writer.write(value.issuer);
        writer.write(value.valid_from_unix);
        writer.write(value.valid_until_unix);
        writer.write(value.fingerprint);
        writer.write(value.problem);
        writer.write(value.proxied);
    }
    static protocol::ConnectionInfo read(Reader& reader)
    {
        protocol::ConnectionInfo value;
        value.state = reader.read<protocol::ConnectionState>();
        value.protocol = reader.read<String>();
        value.cipher = reader.read<String>();
        value.http_version = reader.read<String>();
        value.subject = reader.read<String>();
        value.issuer = reader.read<String>();
        value.valid_from_unix = reader.read<i64>();
        value.valid_until_unix = reader.read<i64>();
        value.fingerprint = reader.read<String>();
        value.problem = reader.read<String>();
        value.proxied = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::PermissionSetting> : EnumWire<protocol::PermissionSetting, 3> { };

template<>
struct Wire<protocol::SitePermission> {
    static constexpr size_t min_size = Wire<protocol::PermissionKind>::min_size + Wire<protocol::PermissionSetting>::min_size;
    static void write(Writer& writer, protocol::SitePermission const& value)
    {
        writer.write(value.permission);
        writer.write(value.setting);
    }
    static protocol::SitePermission read(Reader& reader)
    {
        protocol::SitePermission value;
        value.permission = reader.read<protocol::PermissionKind>();
        value.setting = reader.read<protocol::PermissionSetting>();
        return value;
    }
};

template<>
struct Wire<protocol::SiteInfo> {
    static constexpr size_t min_size = Wire<protocol::ConnectionInfo>::min_size + Wire<Vector<protocol::SitePermission>>::min_size + Wire<u32>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::SiteInfo const& value)
    {
        writer.write(value.connection);
        writer.write(value.permissions);
        writer.write(value.cookies);
        writer.write(value.stored_bytes);
    }
    static protocol::SiteInfo read(Reader& reader)
    {
        protocol::SiteInfo value;
        value.connection = reader.read<protocol::ConnectionInfo>();
        value.permissions = reader.read<Vector<protocol::SitePermission>>();
        value.cookies = reader.read<u32>();
        value.stored_bytes = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::SiteData> {
    static constexpr size_t min_size = Wire<String>::min_size + Wire<u32>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::SiteData const& value)
    {
        writer.write(value.site);
        writer.write(value.cookies);
        writer.write(value.stored_bytes);
    }
    static protocol::SiteData read(Reader& reader)
    {
        protocol::SiteData value;
        value.site = reader.read<String>();
        value.cookies = reader.read<u32>();
        value.stored_bytes = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::BlockedHost> {
    static constexpr size_t min_size = Wire<String>::min_size + Wire<String>::min_size + Wire<u32>::min_size;
    static void write(Writer& writer, protocol::BlockedHost const& value)
    {
        writer.write(value.host);
        writer.write(value.kind);
        writer.write(value.count);
    }
    static protocol::BlockedHost read(Reader& reader)
    {
        protocol::BlockedHost value;
        value.host = reader.read<String>();
        value.kind = reader.read<String>();
        value.count = reader.read<u32>();
        return value;
    }
};

template<>
struct Wire<protocol::BlockList> {
    static constexpr size_t min_size = Wire<String>::min_size + Wire<String>::min_size + Wire<bool>::min_size + Wire<Vector<u8>>::min_size;
    static void write(Writer& writer, protocol::BlockList const& value)
    {
        writer.write(value.id);
        writer.write(value.name);
        writer.write(value.enabled);
        writer.write(value.bytes);
    }
    static protocol::BlockList read(Reader& reader)
    {
        protocol::BlockList value;
        value.id = reader.read<String>();
        value.name = reader.read<String>();
        value.enabled = reader.read<bool>();
        value.bytes = reader.read<Vector<u8>>();
        return value;
    }
};

template<>
struct Wire<protocol::ProxyMode> : EnumWire<protocol::ProxyMode, 4> { };

template<>
struct Wire<protocol::ProxyOptions> {
    static constexpr size_t min_size = Wire<protocol::ProxyMode>::min_size + Wire<String>::min_size + Wire<String>::min_size + Wire<String>::min_size + Wire<Vector<String>>::min_size;
    static void write(Writer& writer, protocol::ProxyOptions const& value)
    {
        writer.write(value.mode);
        writer.write(value.url);
        writer.write(value.username);
        writer.write(value.password);
        writer.write(value.bypass);
    }
    static protocol::ProxyOptions read(Reader& reader)
    {
        protocol::ProxyOptions value;
        value.mode = reader.read<protocol::ProxyMode>();
        value.url = reader.read<String>();
        value.username = reader.read<String>();
        value.password = reader.read<String>();
        value.bypass = reader.read<Vector<String>>();
        return value;
    }
};

template<>
struct Wire<protocol::DnsMode> : EnumWire<protocol::DnsMode, 3> { };

template<>
struct Wire<protocol::AutoplayMode> : EnumWire<protocol::AutoplayMode, 3> { };

template<>
struct Wire<protocol::PageScheme> : EnumWire<protocol::PageScheme, 3> { };

template<>
struct Wire<protocol::Preferences> {
    static constexpr size_t min_size = Wire<Vector<String>>::min_size + Wire<protocol::PageScheme>::min_size + Wire<bool>::min_size + Wire<protocol::AutoplayMode>::min_size + Wire<bool>::min_size + Wire<bool>::min_size + Wire<protocol::DnsMode>::min_size + Wire<String>::min_size + Wire<bool>::min_size + Wire<bool>::min_size + Wire<f64>::min_size + Wire<bool>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::Preferences const& value)
    {
        writer.write(value.languages);
        writer.write(value.page_scheme);
        writer.write(value.reduced_motion);
        writer.write(value.autoplay);
        writer.write(value.block_popups);
        writer.write(value.global_privacy_control);
        writer.write(value.dns_mode);
        writer.write(value.dns_server);
        writer.write(value.autoscroll);
        writer.write(value.javascript);
        writer.write(value.default_zoom);
        writer.write(value.report_logins);
        writer.write(value.content_blocking);
    }
    static protocol::Preferences read(Reader& reader)
    {
        protocol::Preferences value;
        value.languages = reader.read<Vector<String>>();
        value.page_scheme = reader.read<protocol::PageScheme>();
        value.reduced_motion = reader.read<bool>();
        value.autoplay = reader.read<protocol::AutoplayMode>();
        value.block_popups = reader.read<bool>();
        value.global_privacy_control = reader.read<bool>();
        value.dns_mode = reader.read<protocol::DnsMode>();
        value.dns_server = reader.read<String>();
        value.autoscroll = reader.read<bool>();
        value.javascript = reader.read<bool>();
        value.default_zoom = reader.read<f64>();
        value.report_logins = reader.read<bool>();
        value.content_blocking = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::ClearDataOptions> {
    static constexpr size_t min_size = Wire<i64>::min_size + Wire<bool>::min_size + Wire<bool>::min_size + Wire<bool>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::ClearDataOptions const& value)
    {
        writer.write(value.since_unix);
        writer.write(value.cookies_and_storage);
        writer.write(value.cache);
        writer.write(value.history);
        writer.write(value.downloads);
    }
    static protocol::ClearDataOptions read(Reader& reader)
    {
        protocol::ClearDataOptions value;
        value.since_unix = reader.read<i64>();
        value.cookies_and_storage = reader.read<bool>();
        value.cache = reader.read<bool>();
        value.history = reader.read<bool>();
        value.downloads = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::LoginKind> : EnumWire<protocol::LoginKind, 3> { };

template<>
struct Wire<protocol::LoginField> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size + Wire<String>::min_size + Wire<f32>::min_size + Wire<f32>::min_size + Wire<f32>::min_size + Wire<f32>::min_size + Wire<bool>::min_size + Wire<bool>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::LoginField const& value)
    {
        writer.write(value.view_id);
        writer.write(value.document);
        writer.write(value.origin);
        writer.write(value.x);
        writer.write(value.y);
        writer.write(value.width);
        writer.write(value.height);
        writer.write(value.is_password);
        writer.write(value.is_new_password);
        writer.write(value.by_user);
    }
    static protocol::LoginField read(Reader& reader)
    {
        protocol::LoginField value;
        value.view_id = reader.read<u64>();
        value.document = reader.read<String>();
        value.origin = reader.read<String>();
        value.x = reader.read<f32>();
        value.y = reader.read<f32>();
        value.width = reader.read<f32>();
        value.height = reader.read<f32>();
        value.is_password = reader.read<bool>();
        value.is_new_password = reader.read<bool>();
        value.by_user = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::SubmittedLogin> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size + Wire<protocol::LoginKind>::min_size + Wire<String>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::SubmittedLogin const& value)
    {
        writer.write(value.view_id);
        writer.write(value.origin);
        writer.write(value.kind);
        writer.write(value.username);
        writer.write(value.password);
    }
    static protocol::SubmittedLogin read(Reader& reader)
    {
        protocol::SubmittedLogin value;
        value.view_id = reader.read<u64>();
        value.origin = reader.read<String>();
        value.kind = reader.read<protocol::LoginKind>();
        value.username = reader.read<String>();
        value.password = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::ProcessInfo> {
    static constexpr size_t min_size = Wire<u32>::min_size + Wire<String>::min_size + Wire<String>::min_size + Wire<u64>::min_size + Wire<f32>::min_size + Wire<Vector<u64>>::min_size;
    static void write(Writer& writer, protocol::ProcessInfo const& value)
    {
        writer.write(value.pid);
        writer.write(value.kind);
        writer.write(value.title);
        writer.write(value.memory_bytes);
        writer.write(value.cpu_percent);
        writer.write(value.views);
    }
    static protocol::ProcessInfo read(Reader& reader)
    {
        protocol::ProcessInfo value;
        value.pid = reader.read<u32>();
        value.kind = reader.read<String>();
        value.title = reader.read<String>();
        value.memory_bytes = reader.read<u64>();
        value.cpu_percent = reader.read<f32>();
        value.views = reader.read<Vector<u64>>();
        return value;
    }
};

template<>
struct Wire<protocol::EngineReply::Empty> : EmptyWire<protocol::EngineReply::Empty> { };

template<>
struct Wire<protocol::EngineReply::ViewCreated> {
    static constexpr size_t min_size = Wire<u64>::min_size;
    static void write(Writer& writer, protocol::EngineReply::ViewCreated const& value)
    {
        writer.write(value.view_id);
    }
    static protocol::EngineReply::ViewCreated read(Reader& reader)
    {
        protocol::EngineReply::ViewCreated value;
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::EngineReply> {
    static constexpr size_t min_size = 1;
    static void write(Writer& writer, protocol::EngineReply const& value) { write_variant<u8>(writer, value.value); }
    static protocol::EngineReply read(Reader& reader) { return { read_variant<u8, decltype(protocol::EngineReply::value)>(reader) }; }
};

template<>
struct Wire<protocol::commands::CreateView> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<protocol::CreateViewOptions>::min_size;
    static void write(Writer& writer, protocol::commands::CreateView const& value)
    {
        writer.write(value.request_id);
        writer.write(value.options);
    }
    static protocol::commands::CreateView read(Reader& reader)
    {
        protocol::commands::CreateView value;
        value.request_id = reader.read<u64>();
        value.options = reader.read<protocol::CreateViewOptions>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::CloseView> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::CloseView const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::CloseView read(Reader& reader)
    {
        protocol::commands::CloseView value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::Navigate> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::Navigate const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.url);
    }
    static protocol::commands::Navigate read(Reader& reader)
    {
        protocol::commands::Navigate value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.url = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::Reload> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::Reload const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::Reload read(Reader& reader)
    {
        protocol::commands::Reload value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::Stop> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::Stop const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::Stop read(Reader& reader)
    {
        protocol::commands::Stop value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::GoBack> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::GoBack const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::GoBack read(Reader& reader)
    {
        protocol::commands::GoBack value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::GoForward> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::GoForward const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::GoForward read(Reader& reader)
    {
        protocol::commands::GoForward value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::Traverse> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<i32>::min_size;
    static void write(Writer& writer, protocol::commands::Traverse const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.delta);
    }
    static protocol::commands::Traverse read(Reader& reader)
    {
        protocol::commands::Traverse value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.delta = reader.read<i32>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::Resize> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<protocol::ViewportSize>::min_size;
    static void write(Writer& writer, protocol::commands::Resize const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.viewport);
    }
    static protocol::commands::Resize read(Reader& reader)
    {
        protocol::commands::Resize value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.viewport = reader.read<protocol::ViewportSize>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ReleaseFrame> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::ReleaseFrame const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.frame_id);
    }
    static protocol::commands::ReleaseFrame read(Reader& reader)
    {
        protocol::commands::ReleaseFrame value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.frame_id = reader.read<u64>();
        reader.require(value.frame_id != 0);
        return value;
    }
};

template<>
struct Wire<protocol::commands::AnswerPopup> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::AnswerPopup const& value)
    {
        writer.write(value.request_id);
        writer.write(value.popup_id);
        writer.write(value.accept);
    }
    static protocol::commands::AnswerPopup read(Reader& reader)
    {
        protocol::commands::AnswerPopup value;
        value.request_id = reader.read<u64>();
        value.popup_id = reader.read<u64>();
        value.accept = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::MouseInput> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<protocol::MouseInput>::min_size;
    static void write(Writer& writer, protocol::commands::MouseInput const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.event);
    }
    static protocol::commands::MouseInput read(Reader& reader)
    {
        protocol::commands::MouseInput value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.event = reader.read<protocol::MouseInput>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::KeyInput> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<protocol::KeyInput>::min_size;
    static void write(Writer& writer, protocol::commands::KeyInput const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.event);
    }
    static protocol::commands::KeyInput read(Reader& reader)
    {
        protocol::commands::KeyInput value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.event = reader.read<protocol::KeyInput>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::TextInput> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<protocol::TextInputEvent>::min_size;
    static void write(Writer& writer, protocol::commands::TextInput const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.event);
    }
    static protocol::commands::TextInput read(Reader& reader)
    {
        protocol::commands::TextInput value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.event = reader.read<protocol::TextInputEvent>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::SetFocus> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::SetFocus const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.focused);
    }
    static protocol::commands::SetFocus read(Reader& reader)
    {
        protocol::commands::SetFocus value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.focused = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::SetVisible> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::SetVisible const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.visible);
    }
    static protocol::commands::SetVisible read(Reader& reader)
    {
        protocol::commands::SetVisible value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.visible = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::SetClipboardText> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::SetClipboardText const& value)
    {
        writer.write(value.request_id);
        writer.write(value.text);
    }
    static protocol::commands::SetClipboardText read(Reader& reader)
    {
        protocol::commands::SetClipboardText value;
        value.request_id = reader.read<u64>();
        value.text = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::CopySelection> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::CopySelection const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::CopySelection read(Reader& reader)
    {
        protocol::commands::CopySelection value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::CutSelection> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::CutSelection const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::CutSelection read(Reader& reader)
    {
        protocol::commands::CutSelection value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::PasteFromClipboard> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::PasteFromClipboard const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::PasteFromClipboard read(Reader& reader)
    {
        protocol::commands::PasteFromClipboard value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::AnswerDialog> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<bool>::min_size + Wire<Optional<String>>::min_size;
    static void write(Writer& writer, protocol::commands::AnswerDialog const& value)
    {
        writer.write(value.request_id);
        writer.write(value.dialog_id);
        writer.write(value.accept);
        writer.write(value.text);
    }
    static protocol::commands::AnswerDialog read(Reader& reader)
    {
        protocol::commands::AnswerDialog value;
        value.request_id = reader.read<u64>();
        value.dialog_id = reader.read<u64>();
        value.accept = reader.read<bool>();
        value.text = reader.read<Optional<String>>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::AnswerClipboardRead> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::AnswerClipboardRead const& value)
    {
        writer.write(value.request_id);
        writer.write(value.read_id);
        writer.write(value.accept);
    }
    static protocol::commands::AnswerClipboardRead read(Reader& reader)
    {
        protocol::commands::AnswerClipboardRead value;
        value.request_id = reader.read<u64>();
        value.read_id = reader.read<u64>();
        reader.require(value.read_id != 0);
        value.accept = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::FindInPage> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::FindInPage const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.query);
    }
    static protocol::commands::FindInPage read(Reader& reader)
    {
        protocol::commands::FindInPage value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.query = reader.read<String>();
        reader.require(has_no_nul(value.query));
        return value;
    }
};

template<>
struct Wire<protocol::commands::FindNext> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::FindNext const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::FindNext read(Reader& reader)
    {
        protocol::commands::FindNext value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::FindPrevious> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::FindPrevious const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::FindPrevious read(Reader& reader)
    {
        protocol::commands::FindPrevious value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::FindEnd> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::FindEnd const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::FindEnd read(Reader& reader)
    {
        protocol::commands::FindEnd value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ZoomIn> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::ZoomIn const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::ZoomIn read(Reader& reader)
    {
        protocol::commands::ZoomIn value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ZoomOut> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::ZoomOut const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::ZoomOut read(Reader& reader)
    {
        protocol::commands::ZoomOut value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ZoomReset> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::ZoomReset const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::ZoomReset read(Reader& reader)
    {
        protocol::commands::ZoomReset value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ContextMenuAction> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<protocol::ContextMenuAction>::min_size;
    static void write(Writer& writer, protocol::commands::ContextMenuAction const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.action);
    }
    static protocol::commands::ContextMenuAction read(Reader& reader)
    {
        protocol::commands::ContextMenuAction value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.action = reader.read<protocol::ContextMenuAction>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ExtensionContextMenuClick> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<u64>::min_size + Wire<u32>::min_size;
    static void write(Writer& writer, protocol::commands::ExtensionContextMenuClick const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.item_id);
        writer.write(value.modifiers);
    }
    static protocol::commands::ExtensionContextMenuClick read(Reader& reader)
    {
        protocol::commands::ExtensionContextMenuClick value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        reader.require(value.view_id != 0);
        value.item_id = reader.read<u64>();
        reader.require(value.item_id != 0);
        value.modifiers = reader.read<u32>();
        reader.require(value.modifiers <= 31u);
        return value;
    }
};

template<>
struct Wire<protocol::commands::DownloadUrl> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<String>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::DownloadUrl const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.url);
        writer.write(value.prompt_for_path);
    }
    static protocol::commands::DownloadUrl read(Reader& reader)
    {
        protocol::commands::DownloadUrl value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.url = reader.read<String>();
        reader.require(has_no_nul(value.url));
        value.prompt_for_path = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::AnswerPermission> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<protocol::PermissionOutcome>::min_size;
    static void write(Writer& writer, protocol::commands::AnswerPermission const& value)
    {
        writer.write(value.request_id);
        writer.write(value.permission_id);
        writer.write(value.outcome);
    }
    static protocol::commands::AnswerPermission read(Reader& reader)
    {
        protocol::commands::AnswerPermission value;
        value.request_id = reader.read<u64>();
        value.permission_id = reader.read<u64>();
        reader.require(value.permission_id != 0);
        value.outcome = reader.read<protocol::PermissionOutcome>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::AnswerAuthentication> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<bool>::min_size + Wire<String>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::AnswerAuthentication const& value)
    {
        writer.write(value.request_id);
        writer.write(value.auth_id);
        writer.write(value.accept);
        writer.write(value.username);
        writer.write(value.password);
    }
    static protocol::commands::AnswerAuthentication read(Reader& reader)
    {
        protocol::commands::AnswerAuthentication value;
        value.request_id = reader.read<u64>();
        value.auth_id = reader.read<u64>();
        reader.require(value.auth_id != 0);
        value.accept = reader.read<bool>();
        value.username = reader.read<String>();
        reader.require(has_no_nul(value.username));
        value.password = reader.read<String>();
        reader.require(has_no_nul(value.password));
        return value;
    }
};

template<>
struct Wire<protocol::commands::AnswerFilePicker> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<Vector<String>>::min_size;
    static void write(Writer& writer, protocol::commands::AnswerFilePicker const& value)
    {
        writer.write(value.request_id);
        writer.write(value.picker_id);
        writer.write(value.paths);
    }
    static protocol::commands::AnswerFilePicker read(Reader& reader)
    {
        protocol::commands::AnswerFilePicker value;
        value.request_id = reader.read<u64>();
        value.picker_id = reader.read<u64>();
        reader.require(value.picker_id != 0);
        value.paths = reader.read<Vector<String>>();
        reader.require(value.paths.size() <= 4096u);
        reader.require(has_no_nul(value.paths));
        reader.require(is_absolute(value.paths));
        return value;
    }
};

template<>
struct Wire<protocol::commands::AnswerDownloadPath> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<Optional<String>>::min_size;
    static void write(Writer& writer, protocol::commands::AnswerDownloadPath const& value)
    {
        writer.write(value.request_id);
        writer.write(value.path_id);
        writer.write(value.path);
    }
    static protocol::commands::AnswerDownloadPath read(Reader& reader)
    {
        protocol::commands::AnswerDownloadPath value;
        value.request_id = reader.read<u64>();
        value.path_id = reader.read<u64>();
        reader.require(value.path_id != 0);
        value.path = reader.read<Optional<String>>();
        reader.require(has_no_nul(value.path));
        reader.require(is_absolute(value.path));
        return value;
    }
};

template<>
struct Wire<protocol::commands::DownloadAction> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<protocol::DownloadAction>::min_size;
    static void write(Writer& writer, protocol::commands::DownloadAction const& value)
    {
        writer.write(value.request_id);
        writer.write(value.download_id);
        writer.write(value.action);
    }
    static protocol::commands::DownloadAction read(Reader& reader)
    {
        protocol::commands::DownloadAction value;
        value.request_id = reader.read<u64>();
        value.download_id = reader.read<u64>();
        reader.require(value.download_id != 0);
        value.action = reader.read<protocol::DownloadAction>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::SyncDownloads> {
    static constexpr size_t min_size = Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::SyncDownloads const& value)
    {
        writer.write(value.request_id);
    }
    static protocol::commands::SyncDownloads read(Reader& reader)
    {
        protocol::commands::SyncDownloads value;
        value.request_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::HistoryList> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size + Wire<u32>::min_size + Wire<u32>::min_size;
    static void write(Writer& writer, protocol::commands::HistoryList const& value)
    {
        writer.write(value.request_id);
        writer.write(value.query);
        writer.write(value.offset);
        writer.write(value.limit);
    }
    static protocol::commands::HistoryList read(Reader& reader)
    {
        protocol::commands::HistoryList value;
        value.request_id = reader.read<u64>();
        value.query = reader.read<String>();
        reader.require(has_no_nul(value.query));
        value.offset = reader.read<u32>();
        value.limit = reader.read<u32>();
        reader.require(value.limit <= 1000u);
        return value;
    }
};

template<>
struct Wire<protocol::commands::HistoryRemove> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::HistoryRemove const& value)
    {
        writer.write(value.request_id);
        writer.write(value.url);
    }
    static protocol::commands::HistoryRemove read(Reader& reader)
    {
        protocol::commands::HistoryRemove value;
        value.request_id = reader.read<u64>();
        value.url = reader.read<String>();
        reader.require(is_nonempty(value.url));
        reader.require(has_no_nul(value.url));
        return value;
    }
};

template<>
struct Wire<protocol::commands::ConfigureSearch> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::ConfigureSearch const& value)
    {
        writer.write(value.request_id);
        writer.write(value.engine);
        writer.write(value.suggestions);
    }
    static protocol::commands::ConfigureSearch read(Reader& reader)
    {
        protocol::commands::ConfigureSearch value;
        value.request_id = reader.read<u64>();
        value.engine = reader.read<String>();
        reader.require(has_no_nul(value.engine));
        value.suggestions = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::AutocompleteQuery> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size + Wire<u32>::min_size;
    static void write(Writer& writer, protocol::commands::AutocompleteQuery const& value)
    {
        writer.write(value.request_id);
        writer.write(value.query);
        writer.write(value.limit);
    }
    static protocol::commands::AutocompleteQuery read(Reader& reader)
    {
        protocol::commands::AutocompleteQuery value;
        value.request_id = reader.read<u64>();
        value.query = reader.read<String>();
        reader.require(has_no_nul(value.query));
        value.limit = reader.read<u32>();
        reader.require(value.limit <= 100u);
        return value;
    }
};

template<>
struct Wire<protocol::commands::ConfigurePresentationGpu> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<Optional<Array<u32, 2>>>::min_size + Wire<Vector<u64>>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::ConfigurePresentationGpu const& value)
    {
        writer.write(value.request_id);
        writer.write(value.render_node);
        writer.write(value.modifiers);
        writer.write(value.enable);
    }
    static protocol::commands::ConfigurePresentationGpu read(Reader& reader)
    {
        protocol::commands::ConfigurePresentationGpu value;
        value.request_id = reader.read<u64>();
        value.render_node = reader.read<Optional<Array<u32, 2>>>();
        value.modifiers = reader.read<Vector<u64>>();
        reader.require(value.modifiers.size() <= 1024u);
        value.enable = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::SetViewCpuFrames> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::SetViewCpuFrames const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.use_cpu);
    }
    static protocol::commands::SetViewCpuFrames read(Reader& reader)
    {
        protocol::commands::SetViewCpuFrames value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.use_cpu = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ExtensionsList> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<Optional<u64>>::min_size;
    static void write(Writer& writer, protocol::commands::ExtensionsList const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::ExtensionsList read(Reader& reader)
    {
        protocol::commands::ExtensionsList value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<Optional<u64>>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ExtensionInstall> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::ExtensionInstall const& value)
    {
        writer.write(value.request_id);
        writer.write(value.path);
    }
    static protocol::commands::ExtensionInstall read(Reader& reader)
    {
        protocol::commands::ExtensionInstall value;
        value.request_id = reader.read<u64>();
        value.path = reader.read<String>();
        reader.require(has_no_nul(value.path));
        reader.require(is_absolute(value.path));
        return value;
    }
};

template<>
struct Wire<protocol::commands::AnswerExtensionInstall> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::AnswerExtensionInstall const& value)
    {
        writer.write(value.request_id);
        writer.write(value.prompt_id);
        writer.write(value.accept);
    }
    static protocol::commands::AnswerExtensionInstall read(Reader& reader)
    {
        protocol::commands::AnswerExtensionInstall value;
        value.request_id = reader.read<u64>();
        value.prompt_id = reader.read<u64>();
        reader.require(value.prompt_id != 0);
        value.accept = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::AnswerExtensionPermission> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::AnswerExtensionPermission const& value)
    {
        writer.write(value.request_id);
        writer.write(value.prompt_id);
        writer.write(value.accept);
    }
    static protocol::commands::AnswerExtensionPermission read(Reader& reader)
    {
        protocol::commands::AnswerExtensionPermission value;
        value.request_id = reader.read<u64>();
        value.prompt_id = reader.read<u64>();
        reader.require(value.prompt_id != 0);
        value.accept = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ExtensionSetEnabled> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::ExtensionSetEnabled const& value)
    {
        writer.write(value.request_id);
        writer.write(value.extension_id);
        writer.write(value.enabled);
    }
    static protocol::commands::ExtensionSetEnabled read(Reader& reader)
    {
        protocol::commands::ExtensionSetEnabled value;
        value.request_id = reader.read<u64>();
        value.extension_id = reader.read<String>();
        reader.require(is_nonempty(value.extension_id));
        reader.require(has_no_nul(value.extension_id));
        value.enabled = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ExtensionRemove> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::ExtensionRemove const& value)
    {
        writer.write(value.request_id);
        writer.write(value.extension_id);
    }
    static protocol::commands::ExtensionRemove read(Reader& reader)
    {
        protocol::commands::ExtensionRemove value;
        value.request_id = reader.read<u64>();
        value.extension_id = reader.read<String>();
        reader.require(is_nonempty(value.extension_id));
        reader.require(has_no_nul(value.extension_id));
        return value;
    }
};

template<>
struct Wire<protocol::commands::ExtensionSetPrivateAllowed> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::ExtensionSetPrivateAllowed const& value)
    {
        writer.write(value.request_id);
        writer.write(value.extension_id);
        writer.write(value.allowed);
    }
    static protocol::commands::ExtensionSetPrivateAllowed read(Reader& reader)
    {
        protocol::commands::ExtensionSetPrivateAllowed value;
        value.request_id = reader.read<u64>();
        value.extension_id = reader.read<String>();
        reader.require(is_nonempty(value.extension_id));
        reader.require(has_no_nul(value.extension_id));
        value.allowed = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ExtensionSetPinned> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::ExtensionSetPinned const& value)
    {
        writer.write(value.request_id);
        writer.write(value.extension_id);
        writer.write(value.pinned);
    }
    static protocol::commands::ExtensionSetPinned read(Reader& reader)
    {
        protocol::commands::ExtensionSetPinned value;
        value.request_id = reader.read<u64>();
        value.extension_id = reader.read<String>();
        reader.require(is_nonempty(value.extension_id));
        reader.require(has_no_nul(value.extension_id));
        value.pinned = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ExtensionSetAllowUnsigned> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::ExtensionSetAllowUnsigned const& value)
    {
        writer.write(value.request_id);
        writer.write(value.enabled);
    }
    static protocol::commands::ExtensionSetAllowUnsigned read(Reader& reader)
    {
        protocol::commands::ExtensionSetAllowUnsigned value;
        value.request_id = reader.read<u64>();
        value.enabled = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ExtensionClickAction> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::ExtensionClickAction const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.extension_id);
    }
    static protocol::commands::ExtensionClickAction read(Reader& reader)
    {
        protocol::commands::ExtensionClickAction value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.extension_id = reader.read<String>();
        reader.require(is_nonempty(value.extension_id));
        reader.require(has_no_nul(value.extension_id));
        return value;
    }
};

template<>
struct Wire<protocol::commands::ExtensionOpenOptions> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::ExtensionOpenOptions const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.extension_id);
    }
    static protocol::commands::ExtensionOpenOptions read(Reader& reader)
    {
        protocol::commands::ExtensionOpenOptions value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.extension_id = reader.read<String>();
        reader.require(is_nonempty(value.extension_id));
        reader.require(has_no_nul(value.extension_id));
        return value;
    }
};

template<>
struct Wire<protocol::commands::ExtensionToggleSidebar> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::ExtensionToggleSidebar const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.extension_id);
    }
    static protocol::commands::ExtensionToggleSidebar read(Reader& reader)
    {
        protocol::commands::ExtensionToggleSidebar value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.extension_id = reader.read<String>();
        reader.require(is_nonempty(value.extension_id));
        reader.require(has_no_nul(value.extension_id));
        return value;
    }
};

template<>
struct Wire<protocol::commands::ExtensionDispatchShortcut> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::ExtensionDispatchShortcut const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.shortcut);
    }
    static protocol::commands::ExtensionDispatchShortcut read(Reader& reader)
    {
        protocol::commands::ExtensionDispatchShortcut value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.shortcut = reader.read<String>();
        reader.require(is_nonempty(value.shortcut));
        reader.require(has_no_nul(value.shortcut));
        return value;
    }
};

template<>
struct Wire<protocol::commands::ExtensionReserveShortcuts> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::ExtensionReserveShortcuts const& value)
    {
        writer.write(value.request_id);
        writer.write(value.shortcuts_json);
    }
    static protocol::commands::ExtensionReserveShortcuts read(Reader& reader)
    {
        protocol::commands::ExtensionReserveShortcuts value;
        value.request_id = reader.read<u64>();
        value.shortcuts_json = reader.read<String>();
        reader.require(has_no_nul(value.shortcuts_json));
        return value;
    }
};

template<>
struct Wire<protocol::commands::ExtensionClosePopup> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::ExtensionClosePopup const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::ExtensionClosePopup read(Reader& reader)
    {
        protocol::commands::ExtensionClosePopup value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ExtensionWindowReport> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::ExtensionWindowReport const& value)
    {
        writer.write(value.request_id);
        writer.write(value.json);
    }
    static protocol::commands::ExtensionWindowReport read(Reader& reader)
    {
        protocol::commands::ExtensionWindowReport value;
        value.request_id = reader.read<u64>();
        value.json = reader.read<String>();
        reader.require(has_no_nul(value.json));
        return value;
    }
};

template<>
struct Wire<protocol::commands::ExtensionWindowRequestDone> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<String>::min_size + Wire<u64>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::ExtensionWindowRequestDone const& value)
    {
        writer.write(value.request_id);
        writer.write(value.window_request_id);
        writer.write(value.error);
        writer.write(value.window_key);
        writer.write(value.has_window_key);
    }
    static protocol::commands::ExtensionWindowRequestDone read(Reader& reader)
    {
        protocol::commands::ExtensionWindowRequestDone value;
        value.request_id = reader.read<u64>();
        value.window_request_id = reader.read<u64>();
        value.error = reader.read<String>();
        reader.require(has_no_nul(value.error));
        value.window_key = reader.read<u64>();
        value.has_window_key = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::HardReload> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::HardReload const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::HardReload read(Reader& reader)
    {
        protocol::commands::HardReload value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::SetZoom> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<f64>::min_size;
    static void write(Writer& writer, protocol::commands::SetZoom const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.zoom);
    }
    static protocol::commands::SetZoom read(Reader& reader)
    {
        protocol::commands::SetZoom value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.zoom = reader.read<f64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::SetMuted> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::SetMuted const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.muted);
    }
    static protocol::commands::SetMuted read(Reader& reader)
    {
        protocol::commands::SetMuted value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.muted = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::SetVolume> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<f64>::min_size;
    static void write(Writer& writer, protocol::commands::SetVolume const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.volume);
    }
    static protocol::commands::SetVolume read(Reader& reader)
    {
        protocol::commands::SetVolume value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.volume = reader.read<f64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::MediaCommand> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<protocol::MediaCommand>::min_size;
    static void write(Writer& writer, protocol::commands::MediaCommand const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.action);
    }
    static protocol::commands::MediaCommand read(Reader& reader)
    {
        protocol::commands::MediaCommand value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.action = reader.read<protocol::MediaCommand>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ExitFullscreen> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::ExitFullscreen const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::ExitFullscreen read(Reader& reader)
    {
        protocol::commands::ExitFullscreen value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::Screenshot> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<protocol::ScreenshotArea>::min_size + Wire<Optional<Array<f32, 4>>>::min_size;
    static void write(Writer& writer, protocol::commands::Screenshot const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.area);
        writer.write(value.rect);
    }
    static protocol::commands::Screenshot read(Reader& reader)
    {
        protocol::commands::Screenshot value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.area = reader.read<protocol::ScreenshotArea>();
        value.rect = reader.read<Optional<Array<f32, 4>>>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::PrintToPdf> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<protocol::PrintOptions>::min_size;
    static void write(Writer& writer, protocol::commands::PrintToPdf const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.options);
    }
    static protocol::commands::PrintToPdf read(Reader& reader)
    {
        protocol::commands::PrintToPdf value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.options = reader.read<protocol::PrintOptions>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::GetPageSource> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::GetPageSource const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::GetPageSource read(Reader& reader)
    {
        protocol::commands::GetPageSource value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::RunScript> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::RunScript const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.source);
    }
    static protocol::commands::RunScript read(Reader& reader)
    {
        protocol::commands::RunScript value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.source = reader.read<String>();
        reader.require(has_no_nul(value.source));
        return value;
    }
};

template<>
struct Wire<protocol::commands::GetViewHistory> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::GetViewHistory const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::GetViewHistory read(Reader& reader)
    {
        protocol::commands::GetViewHistory value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::SnapshotView> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::SnapshotView const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::SnapshotView read(Reader& reader)
    {
        protocol::commands::SnapshotView value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::AnswerSelect> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<Optional<u32>>::min_size;
    static void write(Writer& writer, protocol::commands::AnswerSelect const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.id);
    }
    static protocol::commands::AnswerSelect read(Reader& reader)
    {
        protocol::commands::AnswerSelect value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.id = reader.read<Optional<u32>>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::AnswerColor> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<Optional<u32>>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::AnswerColor const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.color);
        writer.write(value.done);
    }
    static protocol::commands::AnswerColor read(Reader& reader)
    {
        protocol::commands::AnswerColor value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.color = reader.read<Optional<u32>>();
        value.done = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::AnswerDate> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<Optional<String>>::min_size;
    static void write(Writer& writer, protocol::commands::AnswerDate const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.value);
    }
    static protocol::commands::AnswerDate read(Reader& reader)
    {
        protocol::commands::AnswerDate value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.value = reader.read<Optional<String>>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ClickNotification> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::ClickNotification const& value)
    {
        writer.write(value.request_id);
        writer.write(value.notification_id);
    }
    static protocol::commands::ClickNotification read(Reader& reader)
    {
        protocol::commands::ClickNotification value;
        value.request_id = reader.read<u64>();
        value.notification_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::CloseNotification> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::CloseNotification const& value)
    {
        writer.write(value.request_id);
        writer.write(value.notification_id);
    }
    static protocol::commands::CloseNotification read(Reader& reader)
    {
        protocol::commands::CloseNotification value;
        value.request_id = reader.read<u64>();
        value.notification_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::SetPreferences> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<protocol::Preferences>::min_size;
    static void write(Writer& writer, protocol::commands::SetPreferences const& value)
    {
        writer.write(value.request_id);
        writer.write(value.preferences);
    }
    static protocol::commands::SetPreferences read(Reader& reader)
    {
        protocol::commands::SetPreferences value;
        value.request_id = reader.read<u64>();
        value.preferences = reader.read<protocol::Preferences>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::SetProxy> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<protocol::ProxyOptions>::min_size;
    static void write(Writer& writer, protocol::commands::SetProxy const& value)
    {
        writer.write(value.request_id);
        writer.write(value.proxy);
    }
    static protocol::commands::SetProxy read(Reader& reader)
    {
        protocol::commands::SetProxy value;
        value.request_id = reader.read<u64>();
        value.proxy = reader.read<protocol::ProxyOptions>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::GetSiteInfo> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::GetSiteInfo const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
    }
    static protocol::commands::GetSiteInfo read(Reader& reader)
    {
        protocol::commands::GetSiteInfo value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::SetSitePermission> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size + Wire<protocol::PermissionKind>::min_size + Wire<protocol::PermissionSetting>::min_size;
    static void write(Writer& writer, protocol::commands::SetSitePermission const& value)
    {
        writer.write(value.request_id);
        writer.write(value.origin);
        writer.write(value.permission);
        writer.write(value.setting);
    }
    static protocol::commands::SetSitePermission read(Reader& reader)
    {
        protocol::commands::SetSitePermission value;
        value.request_id = reader.read<u64>();
        value.origin = reader.read<String>();
        reader.require(is_nonempty(value.origin));
        reader.require(has_no_nul(value.origin));
        value.permission = reader.read<protocol::PermissionKind>();
        value.setting = reader.read<protocol::PermissionSetting>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ListSiteData> {
    static constexpr size_t min_size = Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::ListSiteData const& value)
    {
        writer.write(value.request_id);
    }
    static protocol::commands::ListSiteData read(Reader& reader)
    {
        protocol::commands::ListSiteData value;
        value.request_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::ClearSite> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::ClearSite const& value)
    {
        writer.write(value.request_id);
        writer.write(value.site);
    }
    static protocol::commands::ClearSite read(Reader& reader)
    {
        protocol::commands::ClearSite value;
        value.request_id = reader.read<u64>();
        value.site = reader.read<String>();
        reader.require(is_nonempty(value.site));
        reader.require(has_no_nul(value.site));
        return value;
    }
};

template<>
struct Wire<protocol::commands::ClearData> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<protocol::ClearDataOptions>::min_size;
    static void write(Writer& writer, protocol::commands::ClearData const& value)
    {
        writer.write(value.request_id);
        writer.write(value.options);
    }
    static protocol::commands::ClearData read(Reader& reader)
    {
        protocol::commands::ClearData value;
        value.request_id = reader.read<u64>();
        value.options = reader.read<protocol::ClearDataOptions>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::SetBlockList> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<protocol::BlockList>::min_size;
    static void write(Writer& writer, protocol::commands::SetBlockList const& value)
    {
        writer.write(value.request_id);
        writer.write(value.list);
    }
    static protocol::commands::SetBlockList read(Reader& reader)
    {
        protocol::commands::SetBlockList value;
        value.request_id = reader.read<u64>();
        value.list = reader.read<protocol::BlockList>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::RemoveBlockList> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::RemoveBlockList const& value)
    {
        writer.write(value.request_id);
        writer.write(value.id);
    }
    static protocol::commands::RemoveBlockList read(Reader& reader)
    {
        protocol::commands::RemoveBlockList value;
        value.request_id = reader.read<u64>();
        value.id = reader.read<String>();
        reader.require(is_nonempty(value.id));
        reader.require(has_no_nul(value.id));
        return value;
    }
};

template<>
struct Wire<protocol::commands::SetBlockRules> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::SetBlockRules const& value)
    {
        writer.write(value.request_id);
        writer.write(value.rules);
    }
    static protocol::commands::SetBlockRules read(Reader& reader)
    {
        protocol::commands::SetBlockRules value;
        value.request_id = reader.read<u64>();
        value.rules = reader.read<String>();
        reader.require(has_no_nul(value.rules));
        return value;
    }
};

template<>
struct Wire<protocol::commands::SetBlockingForSite> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::SetBlockingForSite const& value)
    {
        writer.write(value.request_id);
        writer.write(value.site);
        writer.write(value.enabled);
    }
    static protocol::commands::SetBlockingForSite read(Reader& reader)
    {
        protocol::commands::SetBlockingForSite value;
        value.request_id = reader.read<u64>();
        value.site = reader.read<String>();
        reader.require(is_nonempty(value.site));
        reader.require(has_no_nul(value.site));
        value.enabled = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::Fetch> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size + Wire<u32>::min_size;
    static void write(Writer& writer, protocol::commands::Fetch const& value)
    {
        writer.write(value.request_id);
        writer.write(value.url);
        writer.write(value.max_bytes);
    }
    static protocol::commands::Fetch read(Reader& reader)
    {
        protocol::commands::Fetch value;
        value.request_id = reader.read<u64>();
        value.url = reader.read<String>();
        reader.require(is_nonempty(value.url));
        reader.require(has_no_nul(value.url));
        value.max_bytes = reader.read<u32>();
        reader.require(value.max_bytes != 0);
        return value;
    }
};

template<>
struct Wire<protocol::commands::FillLogin> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<String>::min_size + Wire<String>::min_size + Wire<String>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::commands::FillLogin const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.document);
        writer.write(value.origin);
        writer.write(value.username);
        writer.write(value.password);
    }
    static protocol::commands::FillLogin read(Reader& reader)
    {
        protocol::commands::FillLogin value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.document = reader.read<String>();
        reader.require(is_nonempty(value.document));
        reader.require(has_no_nul(value.document));
        value.origin = reader.read<String>();
        reader.require(is_nonempty(value.origin));
        reader.require(has_no_nul(value.origin));
        value.username = reader.read<String>();
        value.password = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::GetProcesses> {
    static constexpr size_t min_size = Wire<u64>::min_size;
    static void write(Writer& writer, protocol::commands::GetProcesses const& value)
    {
        writer.write(value.request_id);
    }
    static protocol::commands::GetProcesses read(Reader& reader)
    {
        protocol::commands::GetProcesses value;
        value.request_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::commands::EndProcess> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u32>::min_size;
    static void write(Writer& writer, protocol::commands::EndProcess const& value)
    {
        writer.write(value.request_id);
        writer.write(value.pid);
    }
    static protocol::commands::EndProcess read(Reader& reader)
    {
        protocol::commands::EndProcess value;
        value.request_id = reader.read<u64>();
        value.pid = reader.read<u32>();
        reader.require(value.pid != 0);
        return value;
    }
};

template<>
struct Wire<protocol::commands::SetDevTools> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::commands::SetDevTools const& value)
    {
        writer.write(value.request_id);
        writer.write(value.enabled);
    }
    static protocol::commands::SetDevTools read(Reader& reader)
    {
        protocol::commands::SetDevTools value;
        value.request_id = reader.read<u64>();
        value.enabled = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::events::Reply> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<Optional<u64>>::min_size + Wire<String>::min_size + Wire<Variant<protocol::EngineReply, protocol::EngineError>>::min_size;
    static void write(Writer& writer, protocol::events::Reply const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.message);
        writer.write(value.reply);
    }
    static protocol::events::Reply read(Reader& reader)
    {
        protocol::events::Reply value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<Optional<u64>>();
        value.message = reader.read<String>();
        value.reply = reader.read<Variant<protocol::EngineReply, protocol::EngineError>>();
        return value;
    }
};

template<>
struct Wire<protocol::events::LoadStarted> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::LoadStarted const& value)
    {
        writer.write(value.view_id);
        writer.write(value.url);
    }
    static protocol::events::LoadStarted read(Reader& reader)
    {
        protocol::events::LoadStarted value;
        value.view_id = reader.read<u64>();
        value.url = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::UrlChanged> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::UrlChanged const& value)
    {
        writer.write(value.view_id);
        writer.write(value.url);
    }
    static protocol::events::UrlChanged read(Reader& reader)
    {
        protocol::events::UrlChanged value;
        value.view_id = reader.read<u64>();
        value.url = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::TitleChanged> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::TitleChanged const& value)
    {
        writer.write(value.view_id);
        writer.write(value.title);
    }
    static protocol::events::TitleChanged read(Reader& reader)
    {
        protocol::events::TitleChanged value;
        value.view_id = reader.read<u64>();
        value.title = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::LoadProgress> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<f32>::min_size;
    static void write(Writer& writer, protocol::events::LoadProgress const& value)
    {
        writer.write(value.view_id);
        writer.write(value.progress);
    }
    static protocol::events::LoadProgress read(Reader& reader)
    {
        protocol::events::LoadProgress value;
        value.view_id = reader.read<u64>();
        value.progress = reader.read<f32>();
        return value;
    }
};

template<>
struct Wire<protocol::events::HistoryChanged> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<bool>::min_size + Wire<bool>::min_size + Wire<u32>::min_size + Wire<u32>::min_size;
    static void write(Writer& writer, protocol::events::HistoryChanged const& value)
    {
        writer.write(value.view_id);
        writer.write(value.can_go_back);
        writer.write(value.can_go_forward);
        writer.write(value.position);
        writer.write(value.length);
    }
    static protocol::events::HistoryChanged read(Reader& reader)
    {
        protocol::events::HistoryChanged value;
        value.view_id = reader.read<u64>();
        value.can_go_back = reader.read<bool>();
        value.can_go_forward = reader.read<bool>();
        value.position = reader.read<u32>();
        value.length = reader.read<u32>();
        return value;
    }
};

template<>
struct Wire<protocol::events::LoadFinished> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::LoadFinished const& value)
    {
        writer.write(value.view_id);
        writer.write(value.url);
    }
    static protocol::events::LoadFinished read(Reader& reader)
    {
        protocol::events::LoadFinished value;
        value.view_id = reader.read<u64>();
        value.url = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::LoadFailed> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::LoadFailed const& value)
    {
        writer.write(value.view_id);
        writer.write(value.url);
        writer.write(value.message);
    }
    static protocol::events::LoadFailed read(Reader& reader)
    {
        protocol::events::LoadFailed value;
        value.view_id = reader.read<u64>();
        value.url = reader.read<String>();
        value.message = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::FrameReady> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<protocol::FrameData>::min_size;
    static void write(Writer& writer, protocol::events::FrameReady const& value)
    {
        writer.write(value.view_id);
        writer.write(value.frame_id);
        writer.write(value.frame);
    }
    static protocol::events::FrameReady read(Reader& reader)
    {
        protocol::events::FrameReady value;
        value.view_id = reader.read<u64>();
        value.frame_id = reader.read<u64>();
        value.frame = reader.read<protocol::FrameData>();
        return value;
    }
};

template<>
struct Wire<protocol::events::Crashed> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::Crashed const& value)
    {
        writer.write(value.view_id);
        writer.write(value.reason);
    }
    static protocol::events::Crashed read(Reader& reader)
    {
        protocol::events::Crashed value;
        value.view_id = reader.read<u64>();
        value.reason = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::PopupRequested> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<Optional<u64>>::min_size + Wire<String>::min_size + Wire<bool>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::events::PopupRequested const& value)
    {
        writer.write(value.popup_id);
        writer.write(value.opener);
        writer.write(value.url);
        writer.write(value.activate);
        writer.write(value.is_popup);
    }
    static protocol::events::PopupRequested read(Reader& reader)
    {
        protocol::events::PopupRequested value;
        value.popup_id = reader.read<u64>();
        value.opener = reader.read<Optional<u64>>();
        value.url = reader.read<String>();
        value.activate = reader.read<bool>();
        value.is_popup = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ViewClosed> {
    static constexpr size_t min_size = Wire<u64>::min_size;
    static void write(Writer& writer, protocol::events::ViewClosed const& value)
    {
        writer.write(value.view_id);
    }
    static protocol::events::ViewClosed read(Reader& reader)
    {
        protocol::events::ViewClosed value;
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::events::CursorChanged> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<protocol::CursorShape>::min_size;
    static void write(Writer& writer, protocol::events::CursorChanged const& value)
    {
        writer.write(value.view_id);
        writer.write(value.cursor);
    }
    static protocol::events::CursorChanged read(Reader& reader)
    {
        protocol::events::CursorChanged value;
        value.view_id = reader.read<u64>();
        value.cursor = reader.read<protocol::CursorShape>();
        return value;
    }
};

template<>
struct Wire<protocol::events::InputMethodStateChanged> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<protocol::InputMethodState>::min_size;
    static void write(Writer& writer, protocol::events::InputMethodStateChanged const& value)
    {
        writer.write(value.view_id);
        writer.write(value.state);
    }
    static protocol::events::InputMethodStateChanged read(Reader& reader)
    {
        protocol::events::InputMethodStateChanged value;
        value.view_id = reader.read<u64>();
        value.state = reader.read<protocol::InputMethodState>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ClipboardChanged> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::ClipboardChanged const& value)
    {
        writer.write(value.view_id);
        writer.write(value.text);
    }
    static protocol::events::ClipboardChanged read(Reader& reader)
    {
        protocol::events::ClipboardChanged value;
        value.view_id = reader.read<u64>();
        value.text = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::DialogRequested> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<protocol::DialogKind>::min_size + Wire<String>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::DialogRequested const& value)
    {
        writer.write(value.dialog_id);
        writer.write(value.view_id);
        writer.write(value.kind);
        writer.write(value.message);
        writer.write(value.default_text);
    }
    static protocol::events::DialogRequested read(Reader& reader)
    {
        protocol::events::DialogRequested value;
        value.dialog_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.kind = reader.read<protocol::DialogKind>();
        value.message = reader.read<String>();
        value.default_text = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ClipboardReadRequested> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::events::ClipboardReadRequested const& value)
    {
        writer.write(value.read_id);
        writer.write(value.view_id);
    }
    static protocol::events::ClipboardReadRequested read(Reader& reader)
    {
        protocol::events::ClipboardReadRequested value;
        value.read_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::events::FindInPageResult> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u32>::min_size + Wire<Optional<u32>>::min_size;
    static void write(Writer& writer, protocol::events::FindInPageResult const& value)
    {
        writer.write(value.view_id);
        writer.write(value.current_match);
        writer.write(value.total_matches);
    }
    static protocol::events::FindInPageResult read(Reader& reader)
    {
        protocol::events::FindInPageResult value;
        value.view_id = reader.read<u64>();
        value.current_match = reader.read<u32>();
        value.total_matches = reader.read<Optional<u32>>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ZoomChanged> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<f64>::min_size;
    static void write(Writer& writer, protocol::events::ZoomChanged const& value)
    {
        writer.write(value.view_id);
        writer.write(value.zoom);
    }
    static protocol::events::ZoomChanged read(Reader& reader)
    {
        protocol::events::ZoomChanged value;
        value.view_id = reader.read<u64>();
        value.zoom = reader.read<f64>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ContextMenuRequested> : WrapperWire<protocol::events::ContextMenuRequested, protocol::ContextMenuRequested> { };

template<>
struct Wire<protocol::events::PermissionRequested> : WrapperWire<protocol::events::PermissionRequested, protocol::PermissionRequest> { };

template<>
struct Wire<protocol::events::PermissionCancelled> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::events::PermissionCancelled const& value)
    {
        writer.write(value.permission_id);
        writer.write(value.view_id);
    }
    static protocol::events::PermissionCancelled read(Reader& reader)
    {
        protocol::events::PermissionCancelled value;
        value.permission_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::events::AuthenticationRequested> : WrapperWire<protocol::events::AuthenticationRequested, protocol::AuthenticationRequest> { };

template<>
struct Wire<protocol::events::AuthenticationCancelled> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size;
    static void write(Writer& writer, protocol::events::AuthenticationCancelled const& value)
    {
        writer.write(value.auth_id);
        writer.write(value.view_id);
    }
    static protocol::events::AuthenticationCancelled read(Reader& reader)
    {
        protocol::events::AuthenticationCancelled value;
        value.auth_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::events::FilePickerRequested> : WrapperWire<protocol::events::FilePickerRequested, protocol::FilePickerRequest> { };

template<>
struct Wire<protocol::events::DownloadPathRequested> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::DownloadPathRequested const& value)
    {
        writer.write(value.path_id);
        writer.write(value.suggested_path);
    }
    static protocol::events::DownloadPathRequested read(Reader& reader)
    {
        protocol::events::DownloadPathRequested value;
        value.path_id = reader.read<u64>();
        value.suggested_path = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::DownloadChanged> {
    static constexpr size_t min_size = Wire<protocol::DownloadChange>::min_size + Wire<protocol::DownloadEntry>::min_size;
    static void write(Writer& writer, protocol::events::DownloadChanged const& value)
    {
        writer.write(value.change);
        writer.write(value.download);
    }
    static protocol::events::DownloadChanged read(Reader& reader)
    {
        protocol::events::DownloadChanged value;
        value.change = reader.read<protocol::DownloadChange>();
        value.download = reader.read<protocol::DownloadEntry>();
        return value;
    }
};

template<>
struct Wire<protocol::events::HistoryListResult> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<Vector<protocol::HistoryEntry>>::min_size;
    static void write(Writer& writer, protocol::events::HistoryListResult const& value)
    {
        writer.write(value.request_id);
        writer.write(value.entries);
    }
    static protocol::events::HistoryListResult read(Reader& reader)
    {
        protocol::events::HistoryListResult value;
        value.request_id = reader.read<u64>();
        value.entries = reader.read<Vector<protocol::HistoryEntry>>();
        return value;
    }
};

template<>
struct Wire<protocol::events::AutocompleteResults> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<Vector<protocol::AutocompleteEntry>>::min_size;
    static void write(Writer& writer, protocol::events::AutocompleteResults const& value)
    {
        writer.write(value.request_id);
        writer.write(value.entries);
    }
    static protocol::events::AutocompleteResults read(Reader& reader)
    {
        protocol::events::AutocompleteResults value;
        value.request_id = reader.read<u64>();
        value.entries = reader.read<Vector<protocol::AutocompleteEntry>>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ExtensionsChanged> {
    static constexpr size_t min_size = Wire<u32>::min_size;
    static void write(Writer& writer, protocol::events::ExtensionsChanged const& value)
    {
        writer.write(value.change);
    }
    static protocol::events::ExtensionsChanged read(Reader& reader)
    {
        protocol::events::ExtensionsChanged value;
        value.change = reader.read<u32>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ExtensionsState> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::ExtensionsState const& value)
    {
        writer.write(value.request_id);
        writer.write(value.json);
    }
    static protocol::events::ExtensionsState read(Reader& reader)
    {
        protocol::events::ExtensionsState value;
        value.request_id = reader.read<u64>();
        value.json = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ExtensionInstallPrompt> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::ExtensionInstallPrompt const& value)
    {
        writer.write(value.prompt_id);
        writer.write(value.json);
    }
    static protocol::events::ExtensionInstallPrompt read(Reader& reader)
    {
        protocol::events::ExtensionInstallPrompt value;
        value.prompt_id = reader.read<u64>();
        value.json = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ExtensionPermissionPrompt> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::ExtensionPermissionPrompt const& value)
    {
        writer.write(value.prompt_id);
        writer.write(value.json);
    }
    static protocol::events::ExtensionPermissionPrompt read(Reader& reader)
    {
        protocol::events::ExtensionPermissionPrompt value;
        value.prompt_id = reader.read<u64>();
        value.json = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ExtensionPermissionClosed> {
    static constexpr size_t min_size = Wire<u64>::min_size;
    static void write(Writer& writer, protocol::events::ExtensionPermissionClosed const& value)
    {
        writer.write(value.prompt_id);
    }
    static protocol::events::ExtensionPermissionClosed read(Reader& reader)
    {
        protocol::events::ExtensionPermissionClosed value;
        value.prompt_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ExtensionNotice> {
    static constexpr size_t min_size = Wire<String>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::ExtensionNotice const& value)
    {
        writer.write(value.title);
        writer.write(value.text);
    }
    static protocol::events::ExtensionNotice read(Reader& reader)
    {
        protocol::events::ExtensionNotice value;
        value.title = reader.read<String>();
        value.text = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ExtensionWindowRequest> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::ExtensionWindowRequest const& value)
    {
        writer.write(value.request_id);
        writer.write(value.json);
    }
    static protocol::events::ExtensionWindowRequest read(Reader& reader)
    {
        protocol::events::ExtensionWindowRequest value;
        value.request_id = reader.read<u64>();
        value.json = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::FaviconChanged> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<Vector<u8>>::min_size;
    static void write(Writer& writer, protocol::events::FaviconChanged const& value)
    {
        writer.write(value.view_id);
        writer.write(value.png);
    }
    static protocol::events::FaviconChanged read(Reader& reader)
    {
        protocol::events::FaviconChanged value;
        value.view_id = reader.read<u64>();
        value.png = reader.read<Vector<u8>>();
        return value;
    }
};

template<>
struct Wire<protocol::events::IndicatorsChanged> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<protocol::Indicators>::min_size;
    static void write(Writer& writer, protocol::events::IndicatorsChanged const& value)
    {
        writer.write(value.view_id);
        writer.write(value.indicators);
    }
    static protocol::events::IndicatorsChanged read(Reader& reader)
    {
        protocol::events::IndicatorsChanged value;
        value.view_id = reader.read<u64>();
        value.indicators = reader.read<protocol::Indicators>();
        return value;
    }
};

template<>
struct Wire<protocol::events::MediaChanged> : WrapperWire<protocol::events::MediaChanged, protocol::MediaInfo> { };

template<>
struct Wire<protocol::events::LinkHovered> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<Optional<String>>::min_size;
    static void write(Writer& writer, protocol::events::LinkHovered const& value)
    {
        writer.write(value.view_id);
        writer.write(value.url);
    }
    static protocol::events::LinkHovered read(Reader& reader)
    {
        protocol::events::LinkHovered value;
        value.view_id = reader.read<u64>();
        value.url = reader.read<Optional<String>>();
        return value;
    }
};

template<>
struct Wire<protocol::events::TooltipChanged> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<Optional<String>>::min_size;
    static void write(Writer& writer, protocol::events::TooltipChanged const& value)
    {
        writer.write(value.view_id);
        writer.write(value.text);
    }
    static protocol::events::TooltipChanged read(Reader& reader)
    {
        protocol::events::TooltipChanged value;
        value.view_id = reader.read<u64>();
        value.text = reader.read<Optional<String>>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ThemeColorChanged> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<Optional<u32>>::min_size;
    static void write(Writer& writer, protocol::events::ThemeColorChanged const& value)
    {
        writer.write(value.view_id);
        writer.write(value.color);
    }
    static protocol::events::ThemeColorChanged read(Reader& reader)
    {
        protocol::events::ThemeColorChanged value;
        value.view_id = reader.read<u64>();
        value.color = reader.read<Optional<u32>>();
        return value;
    }
};

template<>
struct Wire<protocol::events::FullscreenChanged> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::events::FullscreenChanged const& value)
    {
        writer.write(value.view_id);
        writer.write(value.fullscreen);
    }
    static protocol::events::FullscreenChanged read(Reader& reader)
    {
        protocol::events::FullscreenChanged value;
        value.view_id = reader.read<u64>();
        value.fullscreen = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::events::SelectRequested> : WrapperWire<protocol::events::SelectRequested, protocol::SelectRequest> { };

template<>
struct Wire<protocol::events::ColorRequested> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u32>::min_size;
    static void write(Writer& writer, protocol::events::ColorRequested const& value)
    {
        writer.write(value.view_id);
        writer.write(value.color);
    }
    static protocol::events::ColorRequested read(Reader& reader)
    {
        protocol::events::ColorRequested value;
        value.view_id = reader.read<u64>();
        value.color = reader.read<u32>();
        return value;
    }
};

template<>
struct Wire<protocol::events::DateRequested> : WrapperWire<protocol::events::DateRequested, protocol::DateRequest> { };

template<>
struct Wire<protocol::events::PickerClosed> {
    static constexpr size_t min_size = Wire<u64>::min_size;
    static void write(Writer& writer, protocol::events::PickerClosed const& value)
    {
        writer.write(value.view_id);
    }
    static protocol::events::PickerClosed read(Reader& reader)
    {
        protocol::events::PickerClosed value;
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::events::NotificationShown> : WrapperWire<protocol::events::NotificationShown, protocol::PageNotification> { };

template<>
struct Wire<protocol::events::NotificationClosed> {
    static constexpr size_t min_size = Wire<u64>::min_size;
    static void write(Writer& writer, protocol::events::NotificationClosed const& value)
    {
        writer.write(value.notification_id);
    }
    static protocol::events::NotificationClosed read(Reader& reader)
    {
        protocol::events::NotificationClosed value;
        value.notification_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ExternalLinkRequested> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::ExternalLinkRequested const& value)
    {
        writer.write(value.view_id);
        writer.write(value.url);
    }
    static protocol::events::ExternalLinkRequested read(Reader& reader)
    {
        protocol::events::ExternalLinkRequested value;
        value.view_id = reader.read<u64>();
        value.url = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::LoginFieldFocused> : WrapperWire<protocol::events::LoginFieldFocused, protocol::LoginField> { };

template<>
struct Wire<protocol::events::LoginFieldBlurred> {
    static constexpr size_t min_size = Wire<u64>::min_size;
    static void write(Writer& writer, protocol::events::LoginFieldBlurred const& value)
    {
        writer.write(value.view_id);
    }
    static protocol::events::LoginFieldBlurred read(Reader& reader)
    {
        protocol::events::LoginFieldBlurred value;
        value.view_id = reader.read<u64>();
        return value;
    }
};

template<>
struct Wire<protocol::events::LoginSubmitted> : WrapperWire<protocol::events::LoginSubmitted, protocol::SubmittedLogin> { };

template<>
struct Wire<protocol::events::PageBlockedChanged> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<Vector<protocol::BlockedHost>>::min_size;
    static void write(Writer& writer, protocol::events::PageBlockedChanged const& value)
    {
        writer.write(value.view_id);
        writer.write(value.total);
        writer.write(value.hosts);
    }
    static protocol::events::PageBlockedChanged read(Reader& reader)
    {
        protocol::events::PageBlockedChanged value;
        value.view_id = reader.read<u64>();
        value.total = reader.read<u64>();
        value.hosts = reader.read<Vector<protocol::BlockedHost>>();
        return value;
    }
};

template<>
struct Wire<protocol::events::RequestsBlocked> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<bool>::min_size;
    static void write(Writer& writer, protocol::events::RequestsBlocked const& value)
    {
        writer.write(value.count);
        writer.write(value.private_);
    }
    static protocol::events::RequestsBlocked read(Reader& reader)
    {
        protocol::events::RequestsBlocked value;
        value.count = reader.read<u64>();
        value.private_ = reader.read<bool>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ScreenshotReady> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<u32>::min_size + Wire<u32>::min_size + Wire<Vector<u8>>::min_size;
    static void write(Writer& writer, protocol::events::ScreenshotReady const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.width);
        writer.write(value.height);
        writer.write(value.png);
    }
    static protocol::events::ScreenshotReady read(Reader& reader)
    {
        protocol::events::ScreenshotReady value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.width = reader.read<u32>();
        value.height = reader.read<u32>();
        value.png = reader.read<Vector<u8>>();
        return value;
    }
};

template<>
struct Wire<protocol::events::PageSource> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<String>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::PageSource const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.url);
        writer.write(value.source);
    }
    static protocol::events::PageSource read(Reader& reader)
    {
        protocol::events::PageSource value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.url = reader.read<String>();
        value.source = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ScriptResult> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<Optional<String>>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::ScriptResult const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.json);
        writer.write(value.error);
    }
    static protocol::events::ScriptResult read(Reader& reader)
    {
        protocol::events::ScriptResult value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.json = reader.read<Optional<String>>();
        value.error = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ViewHistory> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<Vector<protocol::HistoryStep>>::min_size + Wire<u32>::min_size;
    static void write(Writer& writer, protocol::events::ViewHistory const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.entries);
        writer.write(value.position);
    }
    static protocol::events::ViewHistory read(Reader& reader)
    {
        protocol::events::ViewHistory value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.entries = reader.read<Vector<protocol::HistoryStep>>();
        value.position = reader.read<u32>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ViewSnapshot> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<Vector<u8>>::min_size;
    static void write(Writer& writer, protocol::events::ViewSnapshot const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.state);
    }
    static protocol::events::ViewSnapshot read(Reader& reader)
    {
        protocol::events::ViewSnapshot value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.state = reader.read<Vector<u8>>();
        return value;
    }
};

template<>
struct Wire<protocol::events::SiteInfoResult> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u64>::min_size + Wire<protocol::SiteInfo>::min_size;
    static void write(Writer& writer, protocol::events::SiteInfoResult const& value)
    {
        writer.write(value.request_id);
        writer.write(value.view_id);
        writer.write(value.info);
    }
    static protocol::events::SiteInfoResult read(Reader& reader)
    {
        protocol::events::SiteInfoResult value;
        value.request_id = reader.read<u64>();
        value.view_id = reader.read<u64>();
        value.info = reader.read<protocol::SiteInfo>();
        return value;
    }
};

template<>
struct Wire<protocol::events::SiteDataResult> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<Vector<protocol::SiteData>>::min_size;
    static void write(Writer& writer, protocol::events::SiteDataResult const& value)
    {
        writer.write(value.request_id);
        writer.write(value.sites);
    }
    static protocol::events::SiteDataResult read(Reader& reader)
    {
        protocol::events::SiteDataResult value;
        value.request_id = reader.read<u64>();
        value.sites = reader.read<Vector<protocol::SiteData>>();
        return value;
    }
};

template<>
struct Wire<protocol::events::Fetched> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<u32>::min_size + Wire<Vector<u8>>::min_size + Wire<String>::min_size;
    static void write(Writer& writer, protocol::events::Fetched const& value)
    {
        writer.write(value.request_id);
        writer.write(value.status);
        writer.write(value.bytes);
        writer.write(value.error);
    }
    static protocol::events::Fetched read(Reader& reader)
    {
        protocol::events::Fetched value;
        value.request_id = reader.read<u64>();
        value.status = reader.read<u32>();
        value.bytes = reader.read<Vector<u8>>();
        value.error = reader.read<String>();
        return value;
    }
};

template<>
struct Wire<protocol::events::Processes> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<Vector<protocol::ProcessInfo>>::min_size;
    static void write(Writer& writer, protocol::events::Processes const& value)
    {
        writer.write(value.request_id);
        writer.write(value.processes);
    }
    static protocol::events::Processes read(Reader& reader)
    {
        protocol::events::Processes value;
        value.request_id = reader.read<u64>();
        value.processes = reader.read<Vector<protocol::ProcessInfo>>();
        return value;
    }
};

template<>
struct Wire<protocol::events::DevTools> {
    static constexpr size_t min_size = Wire<u64>::min_size + Wire<bool>::min_size + Wire<u32>::min_size;
    static void write(Writer& writer, protocol::events::DevTools const& value)
    {
        writer.write(value.request_id);
        writer.write(value.enabled);
        writer.write(value.port);
    }
    static protocol::events::DevTools read(Reader& reader)
    {
        protocol::events::DevTools value;
        value.request_id = reader.read<u64>();
        value.enabled = reader.read<bool>();
        value.port = reader.read<u32>();
        return value;
    }
};

template<>
struct Wire<protocol::events::ShutdownRequested> : EmptyWire<protocol::events::ShutdownRequested> { };

}

namespace solene::protocol {

ErrorOr<Command> decode_command(ReadonlyBytes message)
{
    return wire::decode_message<Command>(message);
}

ErrorOr<Event> decode_event(ReadonlyBytes message)
{
    return wire::decode_message<Event>(message);
}

template<>
void encode(Vector<u8>& out, commands::CreateView const& message)
{
    wire::encode_message(out, 0, message);
}

template<>
void encode(Vector<u8>& out, commands::CloseView const& message)
{
    wire::encode_message(out, 1, message);
}

template<>
void encode(Vector<u8>& out, commands::Navigate const& message)
{
    wire::encode_message(out, 2, message);
}

template<>
void encode(Vector<u8>& out, commands::Reload const& message)
{
    wire::encode_message(out, 3, message);
}

template<>
void encode(Vector<u8>& out, commands::Stop const& message)
{
    wire::encode_message(out, 4, message);
}

template<>
void encode(Vector<u8>& out, commands::GoBack const& message)
{
    wire::encode_message(out, 5, message);
}

template<>
void encode(Vector<u8>& out, commands::GoForward const& message)
{
    wire::encode_message(out, 6, message);
}

template<>
void encode(Vector<u8>& out, commands::Traverse const& message)
{
    wire::encode_message(out, 7, message);
}

template<>
void encode(Vector<u8>& out, commands::Resize const& message)
{
    wire::encode_message(out, 8, message);
}

template<>
void encode(Vector<u8>& out, commands::ReleaseFrame const& message)
{
    wire::encode_message(out, 9, message);
}

template<>
void encode(Vector<u8>& out, commands::AnswerPopup const& message)
{
    wire::encode_message(out, 10, message);
}

template<>
void encode(Vector<u8>& out, commands::MouseInput const& message)
{
    wire::encode_message(out, 11, message);
}

template<>
void encode(Vector<u8>& out, commands::KeyInput const& message)
{
    wire::encode_message(out, 12, message);
}

template<>
void encode(Vector<u8>& out, commands::TextInput const& message)
{
    wire::encode_message(out, 13, message);
}

template<>
void encode(Vector<u8>& out, commands::SetFocus const& message)
{
    wire::encode_message(out, 14, message);
}

template<>
void encode(Vector<u8>& out, commands::SetVisible const& message)
{
    wire::encode_message(out, 15, message);
}

template<>
void encode(Vector<u8>& out, commands::SetClipboardText const& message)
{
    wire::encode_message(out, 16, message);
}

template<>
void encode(Vector<u8>& out, commands::CopySelection const& message)
{
    wire::encode_message(out, 17, message);
}

template<>
void encode(Vector<u8>& out, commands::CutSelection const& message)
{
    wire::encode_message(out, 18, message);
}

template<>
void encode(Vector<u8>& out, commands::PasteFromClipboard const& message)
{
    wire::encode_message(out, 19, message);
}

template<>
void encode(Vector<u8>& out, commands::AnswerDialog const& message)
{
    wire::encode_message(out, 20, message);
}

template<>
void encode(Vector<u8>& out, commands::AnswerClipboardRead const& message)
{
    wire::encode_message(out, 21, message);
}

template<>
void encode(Vector<u8>& out, commands::FindInPage const& message)
{
    wire::encode_message(out, 22, message);
}

template<>
void encode(Vector<u8>& out, commands::FindNext const& message)
{
    wire::encode_message(out, 23, message);
}

template<>
void encode(Vector<u8>& out, commands::FindPrevious const& message)
{
    wire::encode_message(out, 24, message);
}

template<>
void encode(Vector<u8>& out, commands::FindEnd const& message)
{
    wire::encode_message(out, 25, message);
}

template<>
void encode(Vector<u8>& out, commands::ZoomIn const& message)
{
    wire::encode_message(out, 26, message);
}

template<>
void encode(Vector<u8>& out, commands::ZoomOut const& message)
{
    wire::encode_message(out, 27, message);
}

template<>
void encode(Vector<u8>& out, commands::ZoomReset const& message)
{
    wire::encode_message(out, 28, message);
}

template<>
void encode(Vector<u8>& out, commands::ContextMenuAction const& message)
{
    wire::encode_message(out, 29, message);
}

template<>
void encode(Vector<u8>& out, commands::ExtensionContextMenuClick const& message)
{
    wire::encode_message(out, 30, message);
}

template<>
void encode(Vector<u8>& out, commands::DownloadUrl const& message)
{
    wire::encode_message(out, 31, message);
}

template<>
void encode(Vector<u8>& out, commands::AnswerPermission const& message)
{
    wire::encode_message(out, 32, message);
}

template<>
void encode(Vector<u8>& out, commands::AnswerAuthentication const& message)
{
    wire::encode_message(out, 33, message);
}

template<>
void encode(Vector<u8>& out, commands::AnswerFilePicker const& message)
{
    wire::encode_message(out, 34, message);
}

template<>
void encode(Vector<u8>& out, commands::AnswerDownloadPath const& message)
{
    wire::encode_message(out, 35, message);
}

template<>
void encode(Vector<u8>& out, commands::DownloadAction const& message)
{
    wire::encode_message(out, 36, message);
}

template<>
void encode(Vector<u8>& out, commands::SyncDownloads const& message)
{
    wire::encode_message(out, 37, message);
}

template<>
void encode(Vector<u8>& out, commands::HistoryList const& message)
{
    wire::encode_message(out, 38, message);
}

template<>
void encode(Vector<u8>& out, commands::HistoryRemove const& message)
{
    wire::encode_message(out, 39, message);
}

template<>
void encode(Vector<u8>& out, commands::ConfigureSearch const& message)
{
    wire::encode_message(out, 40, message);
}

template<>
void encode(Vector<u8>& out, commands::AutocompleteQuery const& message)
{
    wire::encode_message(out, 41, message);
}

template<>
void encode(Vector<u8>& out, commands::ConfigurePresentationGpu const& message)
{
    wire::encode_message(out, 42, message);
}

template<>
void encode(Vector<u8>& out, commands::SetViewCpuFrames const& message)
{
    wire::encode_message(out, 43, message);
}

template<>
void encode(Vector<u8>& out, commands::ExtensionsList const& message)
{
    wire::encode_message(out, 44, message);
}

template<>
void encode(Vector<u8>& out, commands::ExtensionInstall const& message)
{
    wire::encode_message(out, 45, message);
}

template<>
void encode(Vector<u8>& out, commands::AnswerExtensionInstall const& message)
{
    wire::encode_message(out, 46, message);
}

template<>
void encode(Vector<u8>& out, commands::AnswerExtensionPermission const& message)
{
    wire::encode_message(out, 47, message);
}

template<>
void encode(Vector<u8>& out, commands::ExtensionSetEnabled const& message)
{
    wire::encode_message(out, 48, message);
}

template<>
void encode(Vector<u8>& out, commands::ExtensionRemove const& message)
{
    wire::encode_message(out, 49, message);
}

template<>
void encode(Vector<u8>& out, commands::ExtensionSetPrivateAllowed const& message)
{
    wire::encode_message(out, 50, message);
}

template<>
void encode(Vector<u8>& out, commands::ExtensionSetPinned const& message)
{
    wire::encode_message(out, 51, message);
}

template<>
void encode(Vector<u8>& out, commands::ExtensionSetAllowUnsigned const& message)
{
    wire::encode_message(out, 52, message);
}

template<>
void encode(Vector<u8>& out, commands::ExtensionClickAction const& message)
{
    wire::encode_message(out, 53, message);
}

template<>
void encode(Vector<u8>& out, commands::ExtensionOpenOptions const& message)
{
    wire::encode_message(out, 54, message);
}

template<>
void encode(Vector<u8>& out, commands::ExtensionToggleSidebar const& message)
{
    wire::encode_message(out, 55, message);
}

template<>
void encode(Vector<u8>& out, commands::ExtensionDispatchShortcut const& message)
{
    wire::encode_message(out, 56, message);
}

template<>
void encode(Vector<u8>& out, commands::ExtensionReserveShortcuts const& message)
{
    wire::encode_message(out, 57, message);
}

template<>
void encode(Vector<u8>& out, commands::ExtensionClosePopup const& message)
{
    wire::encode_message(out, 58, message);
}

template<>
void encode(Vector<u8>& out, commands::ExtensionWindowReport const& message)
{
    wire::encode_message(out, 59, message);
}

template<>
void encode(Vector<u8>& out, commands::ExtensionWindowRequestDone const& message)
{
    wire::encode_message(out, 60, message);
}

template<>
void encode(Vector<u8>& out, commands::HardReload const& message)
{
    wire::encode_message(out, 61, message);
}

template<>
void encode(Vector<u8>& out, commands::SetZoom const& message)
{
    wire::encode_message(out, 62, message);
}

template<>
void encode(Vector<u8>& out, commands::SetMuted const& message)
{
    wire::encode_message(out, 63, message);
}

template<>
void encode(Vector<u8>& out, commands::SetVolume const& message)
{
    wire::encode_message(out, 64, message);
}

template<>
void encode(Vector<u8>& out, commands::MediaCommand const& message)
{
    wire::encode_message(out, 65, message);
}

template<>
void encode(Vector<u8>& out, commands::ExitFullscreen const& message)
{
    wire::encode_message(out, 66, message);
}

template<>
void encode(Vector<u8>& out, commands::Screenshot const& message)
{
    wire::encode_message(out, 67, message);
}

template<>
void encode(Vector<u8>& out, commands::PrintToPdf const& message)
{
    wire::encode_message(out, 68, message);
}

template<>
void encode(Vector<u8>& out, commands::GetPageSource const& message)
{
    wire::encode_message(out, 69, message);
}

template<>
void encode(Vector<u8>& out, commands::RunScript const& message)
{
    wire::encode_message(out, 70, message);
}

template<>
void encode(Vector<u8>& out, commands::GetViewHistory const& message)
{
    wire::encode_message(out, 71, message);
}

template<>
void encode(Vector<u8>& out, commands::SnapshotView const& message)
{
    wire::encode_message(out, 72, message);
}

template<>
void encode(Vector<u8>& out, commands::AnswerSelect const& message)
{
    wire::encode_message(out, 73, message);
}

template<>
void encode(Vector<u8>& out, commands::AnswerColor const& message)
{
    wire::encode_message(out, 74, message);
}

template<>
void encode(Vector<u8>& out, commands::AnswerDate const& message)
{
    wire::encode_message(out, 75, message);
}

template<>
void encode(Vector<u8>& out, commands::ClickNotification const& message)
{
    wire::encode_message(out, 76, message);
}

template<>
void encode(Vector<u8>& out, commands::CloseNotification const& message)
{
    wire::encode_message(out, 77, message);
}

template<>
void encode(Vector<u8>& out, commands::SetPreferences const& message)
{
    wire::encode_message(out, 78, message);
}

template<>
void encode(Vector<u8>& out, commands::SetProxy const& message)
{
    wire::encode_message(out, 79, message);
}

template<>
void encode(Vector<u8>& out, commands::GetSiteInfo const& message)
{
    wire::encode_message(out, 80, message);
}

template<>
void encode(Vector<u8>& out, commands::SetSitePermission const& message)
{
    wire::encode_message(out, 81, message);
}

template<>
void encode(Vector<u8>& out, commands::ListSiteData const& message)
{
    wire::encode_message(out, 82, message);
}

template<>
void encode(Vector<u8>& out, commands::ClearSite const& message)
{
    wire::encode_message(out, 83, message);
}

template<>
void encode(Vector<u8>& out, commands::ClearData const& message)
{
    wire::encode_message(out, 84, message);
}

template<>
void encode(Vector<u8>& out, commands::SetBlockList const& message)
{
    wire::encode_message(out, 85, message);
}

template<>
void encode(Vector<u8>& out, commands::RemoveBlockList const& message)
{
    wire::encode_message(out, 86, message);
}

template<>
void encode(Vector<u8>& out, commands::SetBlockRules const& message)
{
    wire::encode_message(out, 87, message);
}

template<>
void encode(Vector<u8>& out, commands::SetBlockingForSite const& message)
{
    wire::encode_message(out, 88, message);
}

template<>
void encode(Vector<u8>& out, commands::Fetch const& message)
{
    wire::encode_message(out, 89, message);
}

template<>
void encode(Vector<u8>& out, commands::FillLogin const& message)
{
    wire::encode_message(out, 90, message);
}

template<>
void encode(Vector<u8>& out, commands::GetProcesses const& message)
{
    wire::encode_message(out, 91, message);
}

template<>
void encode(Vector<u8>& out, commands::EndProcess const& message)
{
    wire::encode_message(out, 92, message);
}

template<>
void encode(Vector<u8>& out, commands::SetDevTools const& message)
{
    wire::encode_message(out, 93, message);
}

template<>
void encode(Vector<u8>& out, events::Reply const& message)
{
    wire::encode_message(out, 0, message);
}

template<>
void encode(Vector<u8>& out, events::LoadStarted const& message)
{
    wire::encode_message(out, 1, message);
}

template<>
void encode(Vector<u8>& out, events::UrlChanged const& message)
{
    wire::encode_message(out, 2, message);
}

template<>
void encode(Vector<u8>& out, events::TitleChanged const& message)
{
    wire::encode_message(out, 3, message);
}

template<>
void encode(Vector<u8>& out, events::LoadProgress const& message)
{
    wire::encode_message(out, 4, message);
}

template<>
void encode(Vector<u8>& out, events::HistoryChanged const& message)
{
    wire::encode_message(out, 5, message);
}

template<>
void encode(Vector<u8>& out, events::LoadFinished const& message)
{
    wire::encode_message(out, 6, message);
}

template<>
void encode(Vector<u8>& out, events::LoadFailed const& message)
{
    wire::encode_message(out, 7, message);
}

template<>
void encode(Vector<u8>& out, events::FrameReady const& message)
{
    wire::encode_message(out, 8, message);
}

template<>
void encode(Vector<u8>& out, events::Crashed const& message)
{
    wire::encode_message(out, 9, message);
}

template<>
void encode(Vector<u8>& out, events::PopupRequested const& message)
{
    wire::encode_message(out, 10, message);
}

template<>
void encode(Vector<u8>& out, events::ViewClosed const& message)
{
    wire::encode_message(out, 11, message);
}

template<>
void encode(Vector<u8>& out, events::CursorChanged const& message)
{
    wire::encode_message(out, 12, message);
}

template<>
void encode(Vector<u8>& out, events::InputMethodStateChanged const& message)
{
    wire::encode_message(out, 13, message);
}

template<>
void encode(Vector<u8>& out, events::ClipboardChanged const& message)
{
    wire::encode_message(out, 14, message);
}

template<>
void encode(Vector<u8>& out, events::DialogRequested const& message)
{
    wire::encode_message(out, 15, message);
}

template<>
void encode(Vector<u8>& out, events::ClipboardReadRequested const& message)
{
    wire::encode_message(out, 16, message);
}

template<>
void encode(Vector<u8>& out, events::FindInPageResult const& message)
{
    wire::encode_message(out, 17, message);
}

template<>
void encode(Vector<u8>& out, events::ZoomChanged const& message)
{
    wire::encode_message(out, 18, message);
}

template<>
void encode(Vector<u8>& out, events::ContextMenuRequested const& message)
{
    wire::encode_message(out, 19, message);
}

template<>
void encode(Vector<u8>& out, events::PermissionRequested const& message)
{
    wire::encode_message(out, 20, message);
}

template<>
void encode(Vector<u8>& out, events::PermissionCancelled const& message)
{
    wire::encode_message(out, 21, message);
}

template<>
void encode(Vector<u8>& out, events::AuthenticationRequested const& message)
{
    wire::encode_message(out, 22, message);
}

template<>
void encode(Vector<u8>& out, events::AuthenticationCancelled const& message)
{
    wire::encode_message(out, 23, message);
}

template<>
void encode(Vector<u8>& out, events::FilePickerRequested const& message)
{
    wire::encode_message(out, 24, message);
}

template<>
void encode(Vector<u8>& out, events::DownloadPathRequested const& message)
{
    wire::encode_message(out, 25, message);
}

template<>
void encode(Vector<u8>& out, events::DownloadChanged const& message)
{
    wire::encode_message(out, 26, message);
}

template<>
void encode(Vector<u8>& out, events::HistoryListResult const& message)
{
    wire::encode_message(out, 27, message);
}

template<>
void encode(Vector<u8>& out, events::AutocompleteResults const& message)
{
    wire::encode_message(out, 28, message);
}

template<>
void encode(Vector<u8>& out, events::ExtensionsChanged const& message)
{
    wire::encode_message(out, 29, message);
}

template<>
void encode(Vector<u8>& out, events::ExtensionsState const& message)
{
    wire::encode_message(out, 30, message);
}

template<>
void encode(Vector<u8>& out, events::ExtensionInstallPrompt const& message)
{
    wire::encode_message(out, 31, message);
}

template<>
void encode(Vector<u8>& out, events::ExtensionPermissionPrompt const& message)
{
    wire::encode_message(out, 32, message);
}

template<>
void encode(Vector<u8>& out, events::ExtensionPermissionClosed const& message)
{
    wire::encode_message(out, 33, message);
}

template<>
void encode(Vector<u8>& out, events::ExtensionNotice const& message)
{
    wire::encode_message(out, 34, message);
}

template<>
void encode(Vector<u8>& out, events::ExtensionWindowRequest const& message)
{
    wire::encode_message(out, 35, message);
}

template<>
void encode(Vector<u8>& out, events::FaviconChanged const& message)
{
    wire::encode_message(out, 36, message);
}

template<>
void encode(Vector<u8>& out, events::IndicatorsChanged const& message)
{
    wire::encode_message(out, 37, message);
}

template<>
void encode(Vector<u8>& out, events::MediaChanged const& message)
{
    wire::encode_message(out, 38, message);
}

template<>
void encode(Vector<u8>& out, events::LinkHovered const& message)
{
    wire::encode_message(out, 39, message);
}

template<>
void encode(Vector<u8>& out, events::TooltipChanged const& message)
{
    wire::encode_message(out, 40, message);
}

template<>
void encode(Vector<u8>& out, events::ThemeColorChanged const& message)
{
    wire::encode_message(out, 41, message);
}

template<>
void encode(Vector<u8>& out, events::FullscreenChanged const& message)
{
    wire::encode_message(out, 42, message);
}

template<>
void encode(Vector<u8>& out, events::SelectRequested const& message)
{
    wire::encode_message(out, 43, message);
}

template<>
void encode(Vector<u8>& out, events::ColorRequested const& message)
{
    wire::encode_message(out, 44, message);
}

template<>
void encode(Vector<u8>& out, events::DateRequested const& message)
{
    wire::encode_message(out, 45, message);
}

template<>
void encode(Vector<u8>& out, events::PickerClosed const& message)
{
    wire::encode_message(out, 46, message);
}

template<>
void encode(Vector<u8>& out, events::NotificationShown const& message)
{
    wire::encode_message(out, 47, message);
}

template<>
void encode(Vector<u8>& out, events::NotificationClosed const& message)
{
    wire::encode_message(out, 48, message);
}

template<>
void encode(Vector<u8>& out, events::ExternalLinkRequested const& message)
{
    wire::encode_message(out, 49, message);
}

template<>
void encode(Vector<u8>& out, events::LoginFieldFocused const& message)
{
    wire::encode_message(out, 50, message);
}

template<>
void encode(Vector<u8>& out, events::LoginFieldBlurred const& message)
{
    wire::encode_message(out, 51, message);
}

template<>
void encode(Vector<u8>& out, events::LoginSubmitted const& message)
{
    wire::encode_message(out, 52, message);
}

template<>
void encode(Vector<u8>& out, events::PageBlockedChanged const& message)
{
    wire::encode_message(out, 53, message);
}

template<>
void encode(Vector<u8>& out, events::RequestsBlocked const& message)
{
    wire::encode_message(out, 54, message);
}

template<>
void encode(Vector<u8>& out, events::ScreenshotReady const& message)
{
    wire::encode_message(out, 55, message);
}

template<>
void encode(Vector<u8>& out, events::PageSource const& message)
{
    wire::encode_message(out, 56, message);
}

template<>
void encode(Vector<u8>& out, events::ScriptResult const& message)
{
    wire::encode_message(out, 57, message);
}

template<>
void encode(Vector<u8>& out, events::ViewHistory const& message)
{
    wire::encode_message(out, 58, message);
}

template<>
void encode(Vector<u8>& out, events::ViewSnapshot const& message)
{
    wire::encode_message(out, 59, message);
}

template<>
void encode(Vector<u8>& out, events::SiteInfoResult const& message)
{
    wire::encode_message(out, 60, message);
}

template<>
void encode(Vector<u8>& out, events::SiteDataResult const& message)
{
    wire::encode_message(out, 61, message);
}

template<>
void encode(Vector<u8>& out, events::Fetched const& message)
{
    wire::encode_message(out, 62, message);
}

template<>
void encode(Vector<u8>& out, events::Processes const& message)
{
    wire::encode_message(out, 63, message);
}

template<>
void encode(Vector<u8>& out, events::DevTools const& message)
{
    wire::encode_message(out, 64, message);
}

template<>
void encode(Vector<u8>& out, events::ShutdownRequested const& message)
{
    wire::encode_message(out, 65, message);
}

}
