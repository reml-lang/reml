const LIMIT = 10_000
const SPAN = 128

function base_primes()
    composite = falses(100)
    primes = Int[]
    for p in 3:2:99
        composite[p] && continue
        push!(primes, p)
        for n in (p * p):(2 * p):99
            composite[n] = true
        end
    end
    primes
end

function count_segment(first, primes)
    stop = min(first + SPAN, LIMIT)
    composite = UInt64(0)
    for p in primes
        p * p >= stop && break
        n = max(p * p, cld(first, p) * p)
        iseven(n) && (n += p)
        for multiple in n:(2 * p):(stop - 1)
            composite |= UInt64(1) << ((multiple - first) ÷ 2)
        end
    end
    cld(stop - first, 2) - count_ones(composite)
end

function main()
    primes = base_primes()
    firsts = 3:SPAN:(LIMIT - 1)
    counts = Vector{Int}(undef, length(firsts))
    Threads.@threads for i in eachindex(firsts)
        counts[i] = count_segment(firsts[i], primes)
    end
    total = 1 + sum(counts)
    println("10000 未満の素数は $(total) 個")
end

main()
