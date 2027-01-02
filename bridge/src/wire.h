// The byte format under protocol.cpp: little endian, no padding, lengths and
// counts as u32, choices as a tag. crates/solene-engine/src/wire.rs is the Rust twin.

#pragma once

#include <AK/Array.h>
#include <AK/Error.h>
#include <AK/LexicalPath.h>
#include <AK/Optional.h>
#include <AK/Span.h>
#include <AK/String.h>
#include <AK/Utf16String.h>
#include <AK/Utf8View.h>
#include <AK/Variant.h>
#include <AK/Vector.h>

#include <bit>
#include <cstring>

namespace solene::wire {

static_assert(std::endian::native == std::endian::little);

// Longest list a decoder accepts. Text and bytes are only bound by the message.
inline constexpr size_t max_list_length = 10'000;

// min_size is the fewest bytes a value takes; it bounds how many list items a message can hold.
template<typename T>
struct Wire;

class Writer {
public:
    explicit Writer(Vector<u8>& out)
        : m_out(out)
    {
    }

    void append(void const* data, size_t size) { m_out.append(static_cast<u8 const*>(data), size); }

    template<typename T>
    void write(T const& value)
    {
        Wire<T>::write(*this, value);
    }

private:
    Vector<u8>& m_out;
};

// Remembers the first problem: later reads return empty values, and finished() is false.
class Reader {
public:
    explicit Reader(ReadonlyBytes message)
        : m_rest(message)
    {
    }

    ReadonlyBytes take(size_t size)
    {
        if (size > m_rest.size()) {
            fail();
            return {};
        }
        auto taken = m_rest.slice(0, size);
        m_rest = m_rest.slice(size);
        return taken;
    }

    template<typename T>
    T read()
    {
        return Wire<T>::read(*this);
    }

    void require(bool valid)
    {
        if (!valid)
            fail();
    }

    void fail()
    {
        m_failed = true;
        m_rest = {};
    }

    size_t remaining() const { return m_rest.size(); }
    bool failed() const { return m_failed; }
    bool finished() const { return !m_failed && m_rest.is_empty(); }

private:
    ReadonlyBytes m_rest;
    bool m_failed { false };
};

template<typename T>
requires(IsArithmetic<T>)
struct Wire<T> {
    static constexpr size_t min_size = sizeof(T);
    static void write(Writer& writer, T value) { writer.append(&value, sizeof(value)); }
    static T read(Reader& reader)
    {
        T value { 0 };
        if (auto bytes = reader.take(sizeof(T)); !bytes.is_empty())
            std::memcpy(&value, bytes.data(), sizeof(T));
        return value;
    }
};

template<>
struct Wire<bool> {
    static constexpr size_t min_size = 1;
    static void write(Writer& writer, bool value) { writer.write<u8>(value ? 1 : 0); }
    static bool read(Reader& reader)
    {
        auto value = reader.read<u8>();
        reader.require(value <= 1);
        return value == 1;
    }
};

inline bool is_well_formed(StringView text)
{
    return Utf8View { text }.validate(AllowLonelySurrogates::No);
}

template<>
struct Wire<String> {
    static constexpr size_t min_size = 4;
    static void write(Writer& writer, String const& value)
    {
        auto text = value.bytes_as_string_view();
        if (!is_well_formed(text)) {
            // Page text can hold lone surrogates; the reader only accepts UTF-8.
            write(writer, Utf16String::from_utf8_with_replacement_character(text, Utf16String::WithBOMHandling::No).to_well_formed_utf8());
            return;
        }
        writer.write<u32>(text.length());
        writer.append(text.characters_without_null_termination(), text.length());
    }
    static String read(Reader& reader)
    {
        auto bytes = reader.take(reader.read<u32>());
        if (bytes.is_empty())
            return {};
        if (!is_well_formed(StringView { bytes })) {
            reader.fail();
            return {};
        }
        return String::from_utf8_without_validation(bytes);
    }
};

template<typename T>
struct Wire<Vector<T>> {
    static constexpr size_t min_size = 4;
    static void write(Writer& writer, Vector<T> const& values)
    {
        writer.write<u32>(values.size());
        if constexpr (IsSame<T, u8>) {
            writer.append(values.data(), values.size());
        } else {
            for (auto const& value : values)
                writer.write(value);
        }
    }
    static Vector<T> read(Reader& reader)
    {
        size_t count = reader.read<u32>();
        Vector<T> values;
        if constexpr (IsSame<T, u8>) {
            auto bytes = reader.take(count);
            values.append(bytes.data(), bytes.size());
        } else {
            reader.require(count <= max_list_length && count * Wire<T>::min_size <= reader.remaining());
            if (reader.failed())
                return values;
            values.ensure_capacity(count);
            for (size_t i = 0; i < count && !reader.failed(); ++i)
                values.append(reader.read<T>());
        }
        return values;
    }
};

template<typename T>
struct Wire<Optional<T>> {
    static constexpr size_t min_size = 1;
    static void write(Writer& writer, Optional<T> const& value)
    {
        writer.write(value.has_value());
        if (value.has_value())
            writer.write(*value);
    }
    static Optional<T> read(Reader& reader)
    {
        if (!reader.read<bool>())
            return {};
        return reader.read<T>();
    }
};

template<typename T, size_t Size>
struct Wire<Array<T, Size>> {
    static constexpr size_t min_size = Size * Wire<T>::min_size;
    static void write(Writer& writer, Array<T, Size> const& values)
    {
        for (auto const& value : values)
            writer.write(value);
    }
    static Array<T, Size> read(Reader& reader)
    {
        Array<T, Size> values;
        for (auto& value : values)
            value = reader.read<T>();
        return values;
    }
};

// A result: true and the value, or false and the error.
template<typename Value, typename Failure>
struct Wire<Variant<Value, Failure>> {
    static constexpr size_t min_size = 1;
    static void write(Writer& writer, Variant<Value, Failure> const& result)
    {
        writer.write(result.template has<Value>());
        result.visit([&](auto const& value) { writer.write(value); });
    }
    static Variant<Value, Failure> read(Reader& reader)
    {
        if (reader.read<bool>())
            return reader.read<Value>();
        return reader.read<Failure>();
    }
};

template<typename T, size_t Count>
struct EnumWire {
    static constexpr size_t min_size = 1;
    static void write(Writer& writer, T value) { writer.write(static_cast<u8>(value)); }
    static T read(Reader& reader)
    {
        auto value = reader.read<u8>();
        reader.require(value < Count);
        return static_cast<T>(value);
    }
};

template<typename T, u8 Known>
struct FlagsWire {
    static constexpr size_t min_size = 1;
    static void write(Writer& writer, T value) { writer.write(value.bits); }
    static T read(Reader& reader)
    {
        auto bits = reader.read<u8>();
        reader.require((bits & ~Known) == 0);
        return { bits };
    }
};

template<typename T>
struct EmptyWire {
    static constexpr size_t min_size = 0;
    static void write(Writer&, T const&) { }
    static T read(Reader&) { return {}; }
};

template<typename T, typename Inner>
struct WrapperWire {
    static constexpr size_t min_size = Wire<Inner>::min_size;
    static void write(Writer& writer, T const& value) { writer.write(value.value); }
    static T read(Reader& reader) { return { reader.read<Inner>() }; }
};

template<typename Tag, typename First, typename... Rest>
void write_variant(Writer& writer, Variant<First, Rest...> const& variant)
{
    Tag tag = 0;
    bool found = variant.template has<First>();
    ((found = found || (++tag, variant.template has<Rest>())), ...);
    writer.write(tag);
    variant.visit([&](auto const& value) { writer.write(value); });
}

template<typename Tag, typename T>
struct VariantReader;

template<typename Tag, typename First, typename... Rest>
struct VariantReader<Tag, Variant<First, Rest...>> {
    using Value = Variant<First, Rest...>;
    template<typename T>
    static Value read_case(Reader& reader) { return reader.read<T>(); }

    static Value read(Reader& reader)
    {
        static constexpr Value (*cases[])(Reader&) = { read_case<First>, read_case<Rest>... };
        auto tag = reader.read<Tag>();
        if (tag >= 1 + sizeof...(Rest)) {
            reader.fail();
            return First {};
        }
        return cases[tag](reader);
    }
};

template<typename Tag, typename T>
T read_variant(Reader& reader)
{
    return VariantReader<Tag, T>::read(reader);
}

template<typename Message>
ErrorOr<Message> decode_message(ReadonlyBytes bytes)
{
    Reader reader { bytes };
    auto message = read_variant<u16, Message>(reader);
    if (!reader.finished())
        return Error::from_string_literal("malformed message");
    return message;
}

// The field rules of the schema. They look inside optionals and lists.
template<typename Test>
bool every_text(String const& text, Test test)
{
    return test(text.bytes_as_string_view());
}

template<typename T, typename Test>
bool every_text(Optional<T> const& value, Test test)
{
    return !value.has_value() || every_text(*value, test);
}

template<typename T, typename Test>
bool every_text(Vector<T> const& values, Test test)
{
    for (auto const& value : values) {
        if (!every_text(value, test))
            return false;
    }
    return true;
}

inline bool is_nonempty(auto const& value)
{
    return every_text(value, [](StringView text) { return !text.is_empty(); });
}

inline bool has_no_nul(auto const& value)
{
    return every_text(value, [](StringView text) { return !text.contains('\0'); });
}

inline bool is_absolute(auto const& value)
{
    return every_text(value, [](StringView text) { return LexicalPath { text }.is_absolute(); });
}

}
