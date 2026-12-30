// SPDX-License-Identifier: Apache-2.0
// Run in the generated consumer module with go build soak.go.
package main

import (
	"fmt"
	cf "github.com/watsonsong/ConfigForge/runtime/go"
	"os"
	"runtime"
	c "sample/out/client_code/go"
	s "sample/out/server_code/go"
	"sync"
	"time"
)

func must(ok bool) {
	if !ok {
		panic("incorrect query result")
	}
}
func cycle(i int) {
	f := []string{"json", "bin", "messagepack", "bin", "messagepack"}[i%5]
	dir := map[string]string{"json": "json", "bin": "binary", "messagepack": "msgpack"}[f]
	if i%5 >= 3 {
		l := cf.Files{Root: os.DirFS("out/server_data/" + dir), Format: f}
		g, e := s.Load(l)
		if e != nil {
			panic(e)
		}
		lazy := s.NewLazy(l)
		parallel(func() {
			rows, e := lazy.Items()
			if e != nil {
				panic(e)
			}
			item, ok := rows.ByID(2001)
			must(ok && item.Price() == 5)
			level, ok := g.ClassLevels().ByClassLevel(1, 2)
			must(ok && level.MinExp() == 100)
			linked, ok, e := lazy.GameRulesStarterItems(*g.GameRules())
			must(e == nil && ok && linked[1].ID() == 2002)
		})
		if e := lazy.PreloadAll(); e != nil {
			panic(e)
		}
		return
	}
	l := cf.Files{Root: os.DirFS("out/client_data/" + dir), Format: f}
	g, e := c.Load(l)
	if e != nil {
		panic(e)
	}
	lazy := c.NewLazy(l)
	parallel(func() {
		rows, e := lazy.Items()
		if e != nil {
			panic(e)
		}
		item, ok := rows.ByID(2001)
		must(ok && item.Price() == 5 && item.Name() == "Iron Ore")
		group := g.Items().ByRarity(2)
		must(len(group) == 4 && group[3].ID() == 4001)
		linked, ok, e := lazy.GameRulesStarterItems(*g.GameRules())
		must(e == nil && ok && linked[1].ID() == 2002)
	})
	if e := lazy.PreloadAll(); e != nil {
		panic(e)
	}
}
func parallel(fn func()) {
	var wg sync.WaitGroup
	for range 16 {
		wg.Go(fn)
	}
	wg.Wait()
}
func main() {
	d, e := time.ParseDuration(os.Args[1])
	if e != nil || d <= 0 {
		panic("expected duration")
	}
	start := time.Now()
	next := start
	count := 0
	for {
		for range 5 {
			cycle(count)
			count++
		}
		if time.Now().After(next) || time.Since(start) >= d {
			runtime.GC()
			var m runtime.MemStats
			runtime.ReadMemStats(&m)
			fmt.Printf("%.3f,%d,%d,%d,%d,%d\n", time.Since(start).Seconds(), count, m.HeapAlloc, m.HeapObjects, runtime.NumGoroutine(), m.NumGC)
			next = time.Now().Add(30 * time.Second)
			if time.Since(start) >= d {
				return
			}
		}
	}
}
