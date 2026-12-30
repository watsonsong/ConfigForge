// SPDX-License-Identifier: Apache-2.0
// macOS and Linux. Each invocation measures one target/format/mode in isolation.
package main

import (
	"encoding/json"
	cf "github.com/watsonsong/ConfigForge/runtime/go"
	"os"
	"runtime"
	c "sample/out/client_code/go"
	s "sample/out/server_code/go"
	"sort"
	"strconv"
	"sync"
	"syscall"
	"time"
)

func verify(ok bool) {
	if !ok {
		panic("query mismatch")
	}
}
func require(e error) {
	if e != nil {
		panic(e)
	}
}

type query func(int64)

func load(l cf.Loader, client, lazy bool) (query, int64) {
	start := time.Now()
	if client {
		if lazy {
			g := c.NewLazy(l)
			_, e := g.Items()
			require(e)
			first := time.Since(start).Nanoseconds()
			require(g.PreloadAll())
			return func(id int64) {
				t, e := g.Items()
				require(e)
				r, ok := t.ByID(id)
				verify(ok && r.ID() == id && r.Price() > 0)
				q, e := g.Quests()
				require(e)
				quest, ok := q.ByID(5001)
				verify(ok)
				costs, ok := quest.Costs()
				verify(ok && costs[0].ItemID() == 2001)
				rules, e := g.GameRules()
				require(e)
				ids, ok, e := g.GameRulesStarterItems(*rules)
				require(e)
				verify(ok && ids[1].ID() == 2002)
			}, first
		}
		g, e := c.Load(l)
		require(e)
		return func(id int64) {
			r, ok := g.Items().ByID(id)
			verify(ok && r.ID() == id && r.Price() > 0)
			quest, ok := g.Quests().ByID(5001)
			verify(ok)
			costs, ok := quest.Costs()
			verify(ok && costs[0].ItemID() == 2001)
			ids, ok, e := g.GameRulesStarterItems(*g.GameRules())
			require(e)
			verify(ok && ids[1].ID() == 2002)
		}, 0
	}
	if lazy {
		g := s.NewLazy(l)
		_, e := g.Items()
		require(e)
		first := time.Since(start).Nanoseconds()
		require(g.PreloadAll())
		return func(id int64) {
			t, e := g.Items()
			require(e)
			r, ok := t.ByID(id)
			verify(ok && r.ID() == id && r.Price() > 0)
			q, e := g.Quests()
			require(e)
			quest, ok := q.ByID(5001)
			verify(ok)
			costs, ok := quest.Costs()
			verify(ok && costs[0].ItemID() == 2001)
			rules, e := g.GameRules()
			require(e)
			ids, ok, e := g.GameRulesStarterItems(*rules)
			require(e)
			verify(ok && ids[1].ID() == 2002)
		}, first
	}
	g, e := s.Load(l)
	require(e)
	return func(id int64) {
		r, ok := g.Items().ByID(id)
		verify(ok && r.ID() == id && r.Price() > 0)
		quest, ok := g.Quests().ByID(5001)
		verify(ok)
		costs, ok := quest.Costs()
		verify(ok && costs[0].ItemID() == 2001)
		ids, ok, e := g.GameRulesStarterItems(*g.GameRules())
		require(e)
		verify(ok && ids[1].ID() == 2002)
	}, 0
}
func stats(a []int64) []int64 {
	sort.Slice(a, func(i, j int) bool { return a[i] < a[j] })
	return []int64{a[(len(a)-1)/2], a[(9*len(a)-1)/10]}
}
func main() {
	target, f, mode := os.Args[1], os.Args[2], os.Args[3]
	n, e := strconv.Atoi(os.Args[4])
	require(e)
	extra, e := strconv.Atoi(os.Args[5])
	require(e)
	verify(n > 0 && extra >= 0)
	dir := map[string]string{"json": "json", "bin": "binary", "messagepack": "msgpack"}[f]
	l := cf.Files{Root: os.DirFS("out/" + target + "_data/" + dir), Format: f}
	var elapsed, first, allocated, heap, concurrent []int64
	runtime.GC()
	var base runtime.MemStats
	runtime.ReadMemStats(&base)
	for i := -1; i < n; i++ {
		runtime.GC()
		var before, after runtime.MemStats
		runtime.ReadMemStats(&before)
		start := time.Now()
		q, t := load(l, target == "client", mode == "lazy")
		ns := time.Since(start).Nanoseconds()
		runtime.ReadMemStats(&after)
		a := after.TotalAlloc - before.TotalAlloc
		q(2001)
		if extra > 0 {
			q(int64(999999 + extra))
		}
		runtime.GC()
		runtime.ReadMemStats(&after)
		start = time.Now()
		var wg sync.WaitGroup
		for k := range 16 {
			wg.Go(func() {
				for j := range 1024 {
					id := 2001
					if extra > 0 {
						id = 1000000 + ((j*16+k)*7919)%extra
					}
					q(int64(id))
				}
			})
		}
		wg.Wait()
		perOp := time.Since(start).Nanoseconds() / 16384
		runtime.KeepAlive(q)
		if i >= 0 {
			elapsed = append(elapsed, ns)
			first = append(first, t)
			allocated = append(allocated, int64(a))
			heap = append(heap, int64(after.HeapAlloc)-int64(base.HeapAlloc))
			concurrent = append(concurrent, perOp)
		}
	}
	var usage syscall.Rusage
	require(syscall.Getrusage(syscall.RUSAGE_SELF, &usage))
	rss := usage.Maxrss
	if runtime.GOOS == "linux" {
		rss *= 1024
	}
	require(json.NewEncoder(os.Stdout).Encode(map[string]any{"target": target, "format": f, "mode": mode, "extra": extra, "samples": n, "load_ns": stats(elapsed), "first_ns": stats(first), "allocated_bytes": stats(allocated), "live_bytes": stats(heap), "mixed_ns_per_op": stats(concurrent), "peak_rss_bytes": rss}))
}
