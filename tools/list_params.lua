-- Phase 0: list the host-automatable parameters of every Paradise Guitar Studio instance
-- in the current REAPER project (any FX whose name contains "Paradise").
-- Prints to the ReaScript console and writes captures/params-NNN.txt next to this project.
-- Load with Actions > New action > Load ReaScript, then run it.

local function scriptDir()
  local path = ({ reaper.get_action_context() })[2]
  return path:match("^(.*)[/\\]") or "."
end

local root = scriptDir() .. "/.."
local capDir = root .. "/captures"
reaper.RecursiveCreateDirectory(capDir, 0)

local n = 1
while reaper.file_exists(string.format("%s/params-%03d.txt", capDir, n)) do n = n + 1 end
local outPath = string.format("%s/params-%03d.txt", capDir, n)

local lines = {}
local function emit(s) lines[#lines + 1] = s end

local found = 0
for t = 0, reaper.CountTracks(0) - 1 do
  local track = reaper.GetTrack(0, t)
  local _, trackName = reaper.GetTrackName(track)
  for fx = 0, reaper.TrackFX_GetCount(track) - 1 do
    local _, fxName = reaper.TrackFX_GetFXName(track, fx, "")
    if fxName:lower():find("paradise", 1, true) then
      found = found + 1
      local count = reaper.TrackFX_GetNumParams(track, fx)
      emit(string.format("Track %d (%s), FX %d: %s, %d parameters", t + 1, trackName, fx + 1, fxName, count))
      for p = 0, count - 1 do
        local _, pname = reaper.TrackFX_GetParamName(track, fx, p, "")
        local _, fval = reaper.TrackFX_GetFormattedParamValue(track, fx, p, "")
        local norm = reaper.TrackFX_GetParamNormalized(track, fx, p)
        emit(string.format("  %d. %s = %s (normalized %.4f)", p, pname, fval, norm))
      end
      emit("")
    end
  end
end

if found == 0 then emit("No FX with 'Paradise' in its name found in this project.") end

local text = table.concat(lines, "\n") .. "\n"
reaper.ShowConsoleMsg(text)
local f = io.open(outPath, "w")
if f then
  f:write(text)
  f:close()
  reaper.ShowConsoleMsg("Written to " .. outPath .. "\n")
else
  reaper.ShowConsoleMsg("Could not write " .. outPath .. "\n")
end
