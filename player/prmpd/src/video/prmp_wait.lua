-- YouTube sends a video only once the time of the advertisement before it has
-- passed, and refuses it until then (HTTP error 403). yt-dlp says from when on
-- (`available_at`), but mpv's own yt-dlp hook waits for that only since 0.42.
-- This waits after the hook, which leaves yt-dlp's answer in a property.
local utils = require "mp.utils"

-- Longer than this would look like a player that hangs.
local LONGEST = 40

mp.add_hook("on_load", 15, function(hook)
    local answer = mp.get_property_native("user-data/mpv/ytdl/json-subprocess-result")
    local video = answer and answer.stdout and utils.parse_json(answer.stdout)
    if type(video) ~= "table" then
        return
    end
    local from = 0
    for _, format in ipairs(video.requested_formats or video.requested_downloads or {video}) do
        if type(format.available_at) == "number" then
            from = math.max(from, format.available_at)
        end
    end
    local wait = math.min(from - os.time(), LONGEST)
    if wait > 0 then
        mp.msg.warn(("the site sends this video in %d s; waiting"):format(wait))
        hook:defer()
        mp.add_timeout(wait, function() hook:cont() end)
    end
end)
