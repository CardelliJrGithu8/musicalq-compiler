// Message-thread half of the param descriptor layer: Table::Builder, descriptor validation and
// the locale-independent text conversion declared in descriptor.h.
//
// Nothing in this file is reachable from the audio thread. The audio-thread entry points
// (Mapping's conversions, Table::at / indexOf) are inline in the headers.

#include <keel/params/table.hpp>

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <utility>

namespace keel::params {

namespace {

/// Longest run of characters any helper here scans, so no malformed (unterminated) string can
/// turn into an unbounded loop.
constexpr std::size_t kMaxTextScan = 4096;

constexpr bool isDigit(char c) noexcept
{
    return c >= '0' && c <= '9';
}

constexpr bool isSpace(char c) noexcept
{
    return c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\f' || c == '\v';
}

constexpr char toLower(char c) noexcept
{
    return (c >= 'A' && c <= 'Z') ? static_cast<char>(c - 'A' + 'a') : c;
}

/// Equality of two NUL-terminated strings, bounded by kMaxTextScan. Null equals only null.
[[nodiscard]] bool sameText(const char* lhs, const char* rhs) noexcept
{
    if (lhs == rhs) {
        return true;
    }
    if (lhs == nullptr || rhs == nullptr) {
        return false;
    }
    for (std::size_t i = 0; i < kMaxTextScan; ++i) {
        if (lhs[i] != rhs[i]) {
            return false;
        }
        if (lhs[i] == '\0') {
            return true;
        }
    }
    return true;
}

/// True when `text`, ignoring leading and trailing whitespace and letter case, is exactly
/// `candidate`. An empty or null candidate never matches.
[[nodiscard]] bool equalsTrimmedIgnoreCase(const char* text, const char* candidate) noexcept
{
    if (text == nullptr || candidate == nullptr || candidate[0] == '\0') {
        return false;
    }
    std::size_t i = 0;
    while (i < kMaxTextScan && isSpace(text[i])) {
        ++i;
    }
    std::size_t j = 0;
    while (j < kMaxTextScan && candidate[j] != '\0') {
        if (toLower(text[i]) != toLower(candidate[j])) {
            return false;
        }
        ++i;
        ++j;
    }
    while (i < kMaxTextScan && isSpace(text[i])) {
        ++i;
    }
    return text[i] == '\0';
}

/// Bounded output cursor with snprintf semantics: it always counts what the full string would
/// need, but writes only what fits, and always leaves the buffer NUL terminated.
struct TextWriter {
    char* buffer = nullptr;
    std::size_t capacity = 0;  ///< Bytes available including the terminator.
    std::size_t length = 0;    ///< Characters the full string would have.

    void put(char c) noexcept
    {
        if (buffer != nullptr && length + 1 < capacity) {
            buffer[length] = c;
        }
        ++length;
    }

    void put(const char* text) noexcept
    {
        if (text == nullptr) {
            return;
        }
        for (std::size_t i = 0; i < kMaxTextScan && text[i] != '\0'; ++i) {
            put(text[i]);
        }
    }

    void terminate() noexcept
    {
        if (buffer == nullptr || capacity == 0) {
            return;
        }
        buffer[(length < capacity) ? length : capacity - 1] = '\0';
    }
};

constexpr std::uint64_t kPow10[7] = {1u, 10u, 100u, 1000u, 10000u, 100000u, 1000000u};

/// Writes `value` in base ten, left padded with zeros to `minDigits`.
void putUnsigned(TextWriter& writer, std::uint64_t value, int minDigits) noexcept
{
    constexpr int kMaxDigits = 20;
    char digits[kMaxDigits] = {};
    int count = 0;
    do {
        digits[count] = static_cast<char>('0' + static_cast<int>(value % 10u));
        ++count;
        value /= 10u;
    } while (value != 0u && count < kMaxDigits);
    while (count < minDigits && count < kMaxDigits) {
        digits[count] = '0';
        ++count;
    }
    for (int i = count; i > 0; --i) {
        writer.put(digits[i - 1]);
    }
}

/// Fixed-notation decimal with `digits` fraction digits, rounded half away from zero. Magnitudes
/// above 1e15 are clamped so the scaled value always fits in a std::uint64_t; a value that rounds
/// to zero never carries a sign.
void putDecimal(TextWriter& writer, double value, int digits) noexcept
{
    bool negative = value < 0.0;
    double magnitude = negative ? -value : value;
    if (!(magnitude == magnitude)) {  // NaN
        magnitude = 0.0;
        negative = false;
    }
    if (!(magnitude <= 1.0e15)) {  // also catches +infinity
        magnitude = 1.0e15;
    }

    int fraction = detail::clampInt(digits, 0, 6);
    double scaled = magnitude * static_cast<double>(kPow10[static_cast<std::size_t>(fraction)]);
    while (fraction > 0 && scaled > 9.0e15) {
        --fraction;
        scaled = magnitude * static_cast<double>(kPow10[static_cast<std::size_t>(fraction)]);
    }
    if (scaled > 9.0e15) {
        scaled = 9.0e15;
    }

    const std::uint64_t rounded = static_cast<std::uint64_t>(scaled + 0.5);
    const std::uint64_t unit = kPow10[static_cast<std::size_t>(fraction)];
    if (negative && rounded != 0u) {
        writer.put('-');
    }
    putUnsigned(writer, rounded / unit, 1);
    if (fraction > 0) {
        writer.put('.');
        putUnsigned(writer, rounded % unit, fraction);
    }
}

/// Fraction digits for a mapping; the rule is documented on `format` in descriptor.h.
[[nodiscard]] int displayDigits(const Mapping& mapping) noexcept
{
    const double a = static_cast<double>(mapping.minPlain());
    const double b = static_cast<double>(mapping.maxPlain());
    const double span = std::fabs(b - a);
    const int count = mapping.stepCount();

    double increment = 0.0;
    bool stepped = false;
    if (count == 1) {
        return 0;  // a single value, and span may be 0
    }
    if (count >= 2) {
        increment = span / static_cast<double>(count - 1);
        stepped = true;
    } else {
        increment = span * 1.0e-3;
    }
    if (!(increment > 0.0)) {
        return 0;
    }

    int digits = static_cast<int>(std::ceil(-std::log10(increment)));
    if (stepped) {
        if (a == std::floor(a) && increment == std::floor(increment)) {
            return 0;  // every legal value is an integer
        }
        digits += 1;  // one guard digit so a spacing like 0.25 prints exactly
    }
    return detail::clampInt(digits, 0, 6);
}

/// Reads a decimal number starting at text[pos], advancing pos past it. Returns false when no
/// digit was found, in which case pos and valueOut are untouched. The result is always finite.
[[nodiscard]] bool parseNumber(const char* text, std::size_t& pos, double& valueOut) noexcept
{
    std::size_t i = pos;
    while (i < kMaxTextScan && isSpace(text[i])) {
        ++i;
    }

    bool negative = false;
    if (text[i] == '+' || text[i] == '-') {
        negative = text[i] == '-';
        ++i;
    }

    double mantissa = 0.0;
    int significant = 0;
    int exponent = 0;
    while (i < kMaxTextScan && isDigit(text[i])) {
        if (significant < 18) {
            mantissa = mantissa * 10.0 + static_cast<double>(text[i] - '0');
            ++significant;
        } else {
            ++exponent;  // beyond double's precision: keep the magnitude, drop the digit
        }
        ++i;
    }
    if (text[i] == '.') {
        ++i;
        while (i < kMaxTextScan && isDigit(text[i])) {
            if (significant < 18) {
                mantissa = mantissa * 10.0 + static_cast<double>(text[i] - '0');
                ++significant;
                --exponent;
            }
            ++i;
        }
    }
    if (significant == 0) {
        return false;
    }

    if (text[i] == 'e' || text[i] == 'E') {
        std::size_t j = i + 1;
        bool exponentNegative = false;
        if (text[j] == '+' || text[j] == '-') {
            exponentNegative = text[j] == '-';
            ++j;
        }
        if (isDigit(text[j])) {
            int magnitude = 0;
            while (j < kMaxTextScan && isDigit(text[j])) {
                if (magnitude < 100000) {
                    magnitude = magnitude * 10 + (text[j] - '0');
                }
                ++j;
            }
            exponent += exponentNegative ? -magnitude : magnitude;
            i = j;
        }
    }

    // Clamped so that mantissa (< 1e18) times the power of ten stays finite in double; the
    // caller clamps into the plain range afterwards anyway.
    const int scale = detail::clampInt(exponent, -200, 200);
    const double value = (scale == 0) ? mantissa : mantissa * std::pow(10.0, static_cast<double>(scale));
    valueOut = negative ? -value : value;
    pos = i;
    return true;
}

constexpr const char* kTrueWords[] = {"on", "true", "yes", "enabled"};
constexpr const char* kFalseWords[] = {"off", "false", "no", "disabled"};

}  // namespace

// ---- Spec validation ------------------------------------------------------------------

bool isValid(const Spec& descriptor) noexcept
{
    if (descriptor.id.empty() || descriptor.id.length() > kMaxIdTextLength) {
        return false;
    }
    if (descriptor.name == nullptr || descriptor.shortName == nullptr || descriptor.unit == nullptr) {
        return false;
    }
    if (!descriptor.mapping.isValid()) {
        return false;
    }
    if (!detail::isFiniteFloat(descriptor.defaultPlain) ||
        descriptor.defaultPlain < descriptor.mapping.lowPlain() ||
        descriptor.defaultPlain > descriptor.mapping.highPlain()) {
        return false;
    }
    if (!detail::isFiniteFloat(descriptor.smoothing.seconds) || descriptor.smoothing.seconds < 0.0f) {
        return false;
    }
    if (descriptor.mapping.kind == MappingKind::Enum) {
        if (descriptor.enumLabels == nullptr) {
            return false;
        }
        const int count = descriptor.mapping.stepCount();
        for (int i = 0; i < count; ++i) {
            if (descriptor.enumLabels[static_cast<std::size_t>(i)] == nullptr) {
                return false;
            }
        }
    }
    return true;
}

// ---- Text conversion ------------------------------------------------------------------------

std::size_t format(const Spec& descriptor, float plain, char* out, std::size_t cap) noexcept
{
    TextWriter writer{out, cap, 0};
    const Mapping& mapping = descriptor.mapping;

    if (mapping.kind == MappingKind::Enum || mapping.kind == MappingKind::Bool) {
        const int index = mapping.stepOfPlain(plain);
        const char* label = nullptr;
        if (descriptor.enumLabels != nullptr && index >= 0 && index < mapping.stepCount()) {
            label = descriptor.enumLabels[static_cast<std::size_t>(index)];
        }
        if (label != nullptr) {
            writer.put(label);
        } else if (mapping.kind == MappingKind::Bool) {
            writer.put(index != 0 ? "On" : "Off");
        } else {
            putUnsigned(writer, static_cast<std::uint64_t>(index), 1);
        }
    } else {
        putDecimal(writer, static_cast<double>(mapping.clampPlain(plain)), displayDigits(mapping));
        if (descriptor.unit != nullptr && descriptor.unit[0] != '\0') {
            writer.put(' ');
            writer.put(descriptor.unit);
        }
    }

    writer.terminate();
    return writer.length;
}

bool parse(const Spec& descriptor, const char* text, float& plainOut) noexcept
{
    if (text == nullptr) {
        return false;
    }
    const Mapping& mapping = descriptor.mapping;
    const int count = mapping.stepCount();

    if (mapping.kind == MappingKind::Enum || mapping.kind == MappingKind::Bool) {
        if (descriptor.enumLabels != nullptr) {
            for (int i = 0; i < count; ++i) {
                if (equalsTrimmedIgnoreCase(text, descriptor.enumLabels[static_cast<std::size_t>(i)])) {
                    plainOut = mapping.plainOfStep(i);
                    return true;
                }
            }
        }
        if (mapping.kind == MappingKind::Bool) {
            for (const char* word : kTrueWords) {
                if (equalsTrimmedIgnoreCase(text, word)) {
                    plainOut = mapping.plainOfStep(1);
                    return true;
                }
            }
            for (const char* word : kFalseWords) {
                if (equalsTrimmedIgnoreCase(text, word)) {
                    plainOut = mapping.plainOfStep(0);
                    return true;
                }
            }
        }

        std::size_t position = 0;
        double numeric = 0.0;
        if (!parseNumber(text, position, numeric)) {
            return false;
        }
        if (mapping.kind == MappingKind::Bool) {
            plainOut = mapping.plainOfStep(numeric != 0.0 ? 1 : 0);
            return true;
        }
        const double index = detail::clampDouble(numeric, 0.0, static_cast<double>(count - 1));
        plainOut = mapping.plainOfStep(static_cast<int>(index + 0.5));
        return true;
    }

    std::size_t position = 0;
    double numeric = 0.0;
    if (!parseNumber(text, position, numeric)) {
        return false;
    }
    const double limit = static_cast<double>((std::numeric_limits<float>::max)());
    const float clamped = mapping.clampPlain(static_cast<float>(detail::clampDouble(numeric, -limit, limit)));
    plainOut = mapping.isStepped() ? mapping.plainOfStep(mapping.stepOfPlain(clamped)) : clamped;
    return true;
}

// ---- Table::Builder ------------------------------------------------------------------------

Table::Builder& Table::Builder::group(const char* name)
{
    const char* const wanted = (name != nullptr) ? name : "";
    for (std::size_t i = 0; i < groups_.size(); ++i) {
        if (sameText(groups_[i], wanted)) {
            currentGroup_ = static_cast<std::uint16_t>(i);
            return *this;
        }
    }
    KEEL_ASSERT(groups_.size() < static_cast<std::size_t>(kMaxGroups) && "Table::Builder too many groups");
    if (groups_.size() >= static_cast<std::size_t>(kMaxGroups)) {
        return *this;
    }
    groups_.push_back(wanted);
    currentGroup_ = static_cast<std::uint16_t>(groups_.size() - 1);
    return *this;
}

Table::Builder::AddResult Table::Builder::tryAdd(const Spec& descriptor)
{
    if (!isValid(descriptor)) {
        return AddResult::InvalidDescriptor;
    }
    if (descriptors_.size() >= static_cast<std::size_t>(kMaxParams)) {
        return AddResult::Full;
    }
    for (const Spec& existing : descriptors_) {
        // Text first: two ids with the same text are the same parameter added twice. Only when
        // the texts differ is an equal hash the 32-bit collision the layout must never contain.
        if (detail::equalIdText(existing.id.text, descriptor.id.text)) {
            return AddResult::DuplicateId;
        }
        if (existing.id.hash == descriptor.id.hash) {
            return AddResult::HashCollision;
        }
    }

    if (groups_.empty()) {
        groups_.push_back("");  // so Spec::group always indexes groupNames()
        currentGroup_ = 0;
    }
    Spec stored = descriptor;
    stored.group = currentGroup_;
    descriptors_.push_back(stored);
    return AddResult::Added;
}

Table::Builder& Table::Builder::add(const Spec& descriptor)
{
    const AddResult result = tryAdd(descriptor);
    KEEL_ASSERT(result == AddResult::Added &&
              "Table::Builder::add rejected a descriptor: invalid, duplicate id, 32-bit id hash "
              "collision, or more than kMaxParams parameters");
    static_cast<void>(result);
    return *this;
}

std::uint32_t Table::Builder::size() const noexcept
{
    return static_cast<std::uint32_t>(descriptors_.size());
}

std::uint32_t Table::Builder::groupCount() const noexcept
{
    return static_cast<std::uint32_t>(groups_.size());
}

bool Table::Builder::contains(Id id) const noexcept
{
    for (const Spec& existing : descriptors_) {
        if (existing.id == id) {
            return true;
        }
    }
    return false;
}

Table Table::Builder::build() const
{
    std::vector<Table::Lookup> lookup;
    lookup.reserve(descriptors_.size());
    for (std::size_t i = 0; i < descriptors_.size(); ++i) {
        lookup.push_back(Table::Lookup{descriptors_[i].id.hash, static_cast<std::uint32_t>(i)});
    }
    std::sort(lookup.begin(), lookup.end(),
              [](const Table::Lookup& a, const Table::Lookup& b) noexcept { return a.hash < b.hash; });

    std::vector<const char*> groups = groups_;
    if (groups.empty() && !descriptors_.empty()) {
        groups.push_back("");
    }
    return Table(descriptors_, std::move(groups), std::move(lookup));
}

}  // namespace keel::params
