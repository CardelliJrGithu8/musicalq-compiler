#pragma once

#include <keel/base/result.hpp>
#include <keel/base/roles.hpp>

#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <span>
#include <vector>

// Minimal file access. Every operation is non-realtime and checked by the RT guard (RS-2, RS-8).

namespace keel::base {

class File {
public:
    enum class Mode : uint8_t {
        Read,
        Write,
        Append,
    };

    File() noexcept = default;
    ~File() noexcept { close(); }
    File(const File&) = delete;
    File& operator=(const File&) = delete;
    File(File&& other) noexcept : file_(other.file_) { other.file_ = nullptr; }
    File& operator=(File&& other) noexcept;

    Status open(const NonRealtime& nrt, const char* path, Mode mode) noexcept;
    void close() noexcept;
    [[nodiscard]] bool isOpen() const noexcept { return file_ != nullptr; }

    /// Reads up to buffer.size() bytes; returns the number read (0 at end of file).
    Result<std::size_t> read(std::span<std::byte> buffer) noexcept;
    Result<std::size_t> write(std::span<const std::byte> data) noexcept;
    /// Absolute byte position, checked against the platform's signed file-offset range.
    /// Seeking past EOF is allowed; a successful seek clears the EOF indicator.
    Status seek(uint64_t offset) noexcept;
    Result<uint64_t> size() noexcept;
    Status flush() noexcept;

private:
    std::FILE* file_ = nullptr;
};

/// Deletes a file; success when it did not exist.
Status removeFile(const NonRealtime& nrt, const char* path) noexcept;

/// True when a regular file (or any openable path) exists at `path`.
[[nodiscard]] bool fileExists(const NonRealtime& nrt, const char* path) noexcept;

/// Reads a whole file (configuration, sessions, presets). Allocates.
[[nodiscard]] Result<std::vector<std::byte>> readFile(const NonRealtime& nrt, const char* path);

/// Writes (replaces) a whole file.
Status writeFile(const NonRealtime& nrt, const char* path, std::span<const std::byte> data) noexcept;

} // namespace keel::base
