local mp = require "mp"
-- Only numeric playback state crosses the party bridge.
local bridge=os.getenv("CIELATA_BRIDGE")
if bridge and bridge~="" then
    local hosting=os.getenv("CIELATA_HOST")=="1"
    local last_update=mp.get_time()
    local last_seek=-10
    local seq=nil
    local stable_since=nil
    local original_speed=nil
    local function adjust(speed)
        if speed then
            original_speed=original_speed or mp.get_property_number("speed",1)
            mp.set_property_number("speed",speed)
        elseif original_speed then
            mp.set_property_number("speed",original_speed)
            original_speed=nil
        end
    end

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
            adjust(nil)
            if not hosting then mp.set_property_bool("pause",true) end
            return
        end
        local now=mp.get_time()
        local t=mp.get_property_number("time-pos")
        if not t then return end
        local stamp,pos,playing,sim,stale
        if line then stamp,pos,playing,sim,stale=line:match("^(%d+) ([%d%.]+) ([01]) ([01]) ([01])$") end
        local buffering=mp.get_property_bool("paused-for-cache") or sim=="1"
        local paused=mp.get_property_bool("pause") or buffering
        local f=io.open(bridge.."/position","w")
        if f then
            f:write(string.format("%.3f %d %.3f %d\n",t,paused and 0 or 1,now,buffering and 1 or 0))
            f:close()
        end
        if hosting then return end
        if stamp and seq~=stamp then
            last_update=now
            seq=stamp
        end
        if stale=="1" or now-last_update>2 then
            adjust(nil)
            mp.set_property_bool("pause",true)
            return
        end
        if not stamp then return end
        local target=tonumber(pos)
        local hold=playing=="0" or sim=="1"
        if mp.get_property_bool("pause")~=hold then mp.set_property_bool("pause",hold) end
        if buffering or mp.get_property_bool("seeking") then
            stable_since=nil
            adjust(nil)
            return
        end
        stable_since=stable_since or now
        local delta=target-t
        local drift=math.abs(delta)
        if drift>(hold and 0.35 or 5) then
            adjust(nil)
            local cache=mp.get_property_number("demuxer-cache-duration")
            local ready=not mp.get_property_bool("demuxer-via-network") or
                not cache or cache>=1 or mp.get_property_bool("eof-reached") or now-stable_since>=4
            if ready and now-stable_since>=0.6 and now-last_seek>=5 then
                last_seek=now
                stable_since=nil
                mp.commandv("seek",target,"absolute+exact")
            end
        elseif not hold and drift>0.3 then
            local correction=drift>2 and 0.10 or 0.05
            adjust(1+(delta>0 and correction or -correction))
        else
            adjust(nil)
        end
    end)
end
