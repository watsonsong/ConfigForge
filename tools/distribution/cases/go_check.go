// SPDX-License-Identifier: Apache-2.0
package main

import (
	"errors"
	"fmt"
	cf "github.com/watsonsong/ConfigForge/runtime/go"
	"os"
	c "sample/out/client_code/go"
	s "sample/out/server_code/go"
	"sync"
)

func check(ok bool) {
	if !ok {
		panic("wrong query result")
	}
}
func main() {
	price := int64(5)
	if len(os.Args) == 2 && os.Args[1] == "updated" {
		price = 6
	}
	bad := cf.Files{Root: os.DirFS("out/server_data/binary"), Format: "bin"}
	_, err := c.NewLazy(bad).Items()
	var failure *cf.Error
	check(errors.As(err, &failure) && failure.Code == "CF_RT_SCHEMA_MISMATCH")

	for _, f := range []string{"json", "bin", "messagepack"} {
		dir := map[string]string{"json": "json", "bin": "binary", "messagepack": "msgpack"}[f]
		l := cf.Files{Root: os.DirFS("out/client_data/" + dir), Format: f}
		g, e := c.Load(l)
		if e != nil {
			panic(e)
		}
		item, ok := g.Items().ByID(2001)
		check(ok && item.Price() == price && item.Name() == "Iron Ore")
		stack, ok := item.Stack()
		check(ok && stack.MaxStack() == 999)
		level, ok := g.ClassLevels().ByClassLevel(1, 2)
		check(ok && level.MinExp() == 100)
		group := g.Items().ByRarity(2)
		check(len(group) == 4 && group[3].ID() == 4001)
		group[0] = group[3]
		check(g.Items().ByRarity(2)[0].ID() == 2001 && len(g.Items().ByRarity(-1)) == 0)
		_, foundMissing := g.Items().ByID(-1)
		check(!foundMissing)
		ids := g.GameRules().StarterItemIds()
		ids[0] = 0
		check(g.GameRules().StarterItemIds()[0] == 2001)
		lazy := c.NewLazy(l)
		linked, found, err := lazy.GameRulesStarterItems(*g.GameRules())
		check(err == nil && found && len(linked) == 2 && linked[1].ID() == 2002)
		var wg sync.WaitGroup
		for range 16 {
			wg.Go(func() {
				t, err := lazy.Items()
				if err != nil {
					panic(err)
				}
				_, ok := t.ByID(2001)
				check(ok)
			})
		}
		wg.Wait()
		if e := lazy.PreloadAll(); e != nil {
			panic(e)
		}
		if f != "json" {
			l.Root = os.DirFS("out/server_data/" + dir)
			server, err := s.Load(l)
			if err != nil {
				panic(err)
			}
			row, ok := server.Items().ByID(2001)
			check(ok && row.Price() == price)
		}
		fmt.Println(f, "OK")
	}
}
