#pragma once
#include <filesystem>
#include <string>
#include <vector>

// Works on the exact geometry that `load` saved. Throws std::exception with a readable message.

// The smallest distance between two items, as JSON. An item is "b3" (a body), "f3.17", "e3.5" or "p1,2,3" (a point).
// Numbers start at 0. `place` holds the three rows of a 3x4 matrix that moves the second item to where the first one is.
// Or "c3.5:0,0,1,10", which is line 5 of the outline where the plane z = 10 cuts body 3.
std::string distance(const std::filesystem::path& exact, const std::wstring& first, const std::wstring& second, const std::wstring& place);

// Sends the outline of each cut, written "3:0,0,1,10". The numbers of the lines are the same every time. An outline is
// empty if the plane is beside the body. If it could not be worked out, it is empty and not at the fine stage.
void outlines(const std::filesystem::path& exact, const std::vector<std::wstring>& cuts);
