local mp = require "mp"
-- Only numeric playback state crosses the party bridge.
local bridge=os.getenv("CIELATA_BRIDGE")
if bridge and bridge~="" then
    local hosting=os.getenv("CIELATA_HOST")=="1"
    local last_update=mp.get_time()
    local last_seek=-10
    local seq=nil

    local function read_state()
        local f=io.open(bridge.."/sync","r")
        if not f then return nil end
        local line=f:read("*l")
        f:close()
        return line
    end
    local timer
    timer=mp.add_periodic_timer(0.15,function()
        local line=read_state()
        if line=="leave" then
            timer:kill()
            if not hosting then mp.set_property_bool("pause",true) end
            return
        end
        local now=mp.get_time()
        local t=mp.get_property_number("time-pos")
        if not t then return end
        if hosting then
            local paused=mp.get_property_bool("pause") or mp.get_property_bool("paused-for-cache")
            local f=io.open(bridge.."/position","w")
            if f then
                f:write(string.format("%.3f %d %.3f\n",t,paused and 0 or 1,now))
                f:close()
            end
            return
        end
        local stamp,pos,playing
        if line then stamp,pos,playing=line:match("^(%d+) ([%d%.]+) ([01])$") end
        if stamp and seq~=stamp then
            last_update=now
            seq=stamp
        end
        if now-last_update>2 then mp.set_property_bool("pause",true) return end
        if not stamp then return end
        local target=tonumber(pos)
        local paused=playing=="0"
        if mp.get_property_bool("pause")~=paused then mp.set_property_bool("pause",paused) end
        if target and math.abs(target-t)>(paused and 0.35 or 1.15) and now-last_seek>0.8 and not mp.get_property_bool("seeking") then
            last_seek=now
            mp.commandv("seek",target,"absolute+exact")
        end
    end)
end


