#pragma once
#include <filesystem>
#include <string>
#include <vector>

// Works on the exact geometry that `load` saved. Throws std::exception with a readable message.

// The smallest distance between two items, as JSON. An item is "b3" (a body), "f3.17", "e3.5" or "p1,2,3" (a point).
// Numbers start at 0. `place` holds the three rows of a 3x4 matrix that moves the second item to where the first one is.
// Or "c3.5:0,0,1,10", which is line 5 of the outline where the plane z = 10 cuts body 3, and "s3.0:0,0,1,10", which is
// the first face that this cut makes. "exact" is false if a closer place, or one body inside the other, cannot be ruled out.
std::string distance(const std::filesystem::path& exact, const std::wstring& first, const std::wstring& second, const std::wstring& place);

// The volume, area and center of mass of every body, as JSON. Each is worked out twice, the second time with more care,
// because OCCT's own estimate of its error can be 400 times too small. "closed" says whether the faces enclose
// something: each edge has a face on both sides, and all of them agree on where the material is. A body whose geometry
// does not make sense is null.
std::string masses(const std::filesystem::path& exact);

// Sends the outline of each cut, written "3:0,0,1,10", and the faces that it makes, which look along the plane's normal.
// If its lines do not close, there are none. The numbers of lines and faces are the same every time. An outline is
// empty if the plane is beside the body. If it could not be worked out, it is empty and not at the fine stage.
void outlines(const std::filesystem::path& exact, const std::vector<std::wstring>& cuts);
