-- ARGV is a repeated tuple of UUID hex, hint hex, expiry seconds, and wire bytes.
local now = tonumber(redis.call('TIME')[1])
local results = {}
for i = 1, #ARGV, 4 do
    local id, hint, expiry, packet = ARGV[i], ARGV[i + 1], tonumber(ARGV[i + 2]), ARGV[i + 3]
    local status = 'expired'
    if expiry > now then
        local key = 'mulenet:v1:packet:' .. id
        local existing = redis.call('GET', key)
        if not existing then
            redis.call('SET', key, packet, 'EXAT', expiry)
            status = 'stored'
        -- Only the high nibble of byte 23 is mutable. Rust validates the low nibble.
        elseif string.sub(existing, 1, 22) == string.sub(packet, 1, 22)
            and string.sub(existing, 24) == string.sub(packet, 24) then
            status = 'duplicate'
        else
            status = 'conflict'
        end
        if status ~= 'conflict' then
            local index = 'mulenet:v1:hint:' .. hint
            redis.call('ZREMRANGEBYLEX', index, '-', '(' .. string.format('%08x', now + 1))
            redis.call('ZADD', index, 0, string.format('%08x', expiry) .. id)
            if redis.call('EXPIRETIME', index) < expiry then
                redis.call('EXPIREAT', index, expiry)
            end
        end
    end
    table.insert(results, status)
end
return results
