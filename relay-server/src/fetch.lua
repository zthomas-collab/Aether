-- Index entries are lexicographically ordered by fixed-width expiry and UUID.
local index = KEYS[1]
local cursor = ARGV[1]
local lower = '-'
if cursor ~= '' then
    lower = '(' .. cursor
end
local now = tonumber(redis.call('TIME')[1])
redis.call('ZREMRANGEBYLEX', index, '-', '(' .. string.format('%08x', now + 1))
local max_bytes, max_packets = tonumber(ARGV[2]), tonumber(ARGV[3])
local members = redis.call('ZRANGEBYLEX', index, lower, '+', 'LIMIT', 0, max_packets + 1)
local packets = {}
local size = 0
local next_cursor = ''
local previous = cursor
for _, member in ipairs(members) do
    local key = 'mulenet:v1:packet:' .. string.sub(member, 9)
    local packet = redis.call('GET', key)
    if packet then
        if #packets == max_packets or size + #packet + 4 > max_bytes then
            next_cursor = previous
            break
        end
        table.insert(packets, packet)
        size = size + #packet + 4
    else
        redis.call('ZREM', index, member)
    end
    previous = member
end
-- Advance across holes even if all candidates in the inspected window disappeared.
if next_cursor == '' and #members == max_packets + 1 then
    next_cursor = previous
end
return {next_cursor, packets}
