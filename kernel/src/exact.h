#pragma once
#include <filesystem>
#include <string>

// Works on the exact geometry that `load` saved. Throws std::exception with a readable message.

// The smallest distance between two items, as JSON. An item is "b3" (a body), "f3.17", "e3.5" or "p1,2,3" (a point).
// Numbers start at 0. `place` holds the three rows of a 3x4 matrix that moves the second item to where the first one is.
std::string distance(const std::filesystem::path& exact, const std::wstring& first, const std::wstring& second, const std::wstring& place);
