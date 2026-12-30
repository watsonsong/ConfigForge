// SPDX-License-Identifier: Apache-2.0
package forge

import (
	"encoding/binary"
	"errors"
	"math"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"testing/fstest"
)

func input(b []byte, f string) Files {
	if f == "messagepack" {
		return Files{fstest.MapFS{"x.msgpack": &fstest.MapFile{Data: b}}, f}
	}
	return Files{fstest.MapFS{"x." + f: &fstest.MapFile{Data: b}}, f}
}
func want(t *testing.T, e error, code string) {
	t.Helper()
	var x *Error
	if !errors.As(e, &x) || x.Code != "CF_RT_"+code || x.Path == "" {
		t.Fatalf("want %s, got %v", code, e)
	}
}
func TestErrors(t *testing.T) {
	for _, c := range []struct{ data, code string }{
		{"{}", "NOT_FOUND"}, {`{"x":null}`, "NOT_FOUND"}, {`{"x":"9223372036854775808"}`, "DECODE"}, {`{"x":true}`, "TYPE_MISMATCH"}, {`{}{}`, "DECODE"}} {
		_, err := Object(input([]byte(c.data), "json"), "x", 0, func(v Value) int64 { return Wide(v.Child("x")) })
		want(t, err, c.code)
	}
	_, _, e := input(nil, "json").Open("../x")
	want(t, e, "INVALID_PATH")
	_, _, e = input(nil, "json").Open("missing")
	want(t, e, "IO")
}
func TestWidths(t *testing.T) {
	x, e := Object(input([]byte(`{"a":"18446744073709551615","b":"-9223372036854775808","c":"0"}`), "json"), "x", 0, func(v Value) bool {
		return Unsigned(v.Child("a")) == math.MaxUint64 && Wide(v.Child("b")) == math.MinInt64 && v.Has("c", nil, 0) && !Bool(v.Child("c"))
	})
	if e != nil || !*x {
		t.Fatal(e)
	}
}
func TestBinary(t *testing.T) {
	for _, n := range []int{7, 8, 9, 255, 256, 257} {
		b := make([]byte, 16+(n+7)/8)
		copy(b, "CFGB")
		b[4] = 1
		b[6] = 16
		b[len(b)-1] = 1 << ((n - 1) % 8)
		read := func(v Value) bool { return v.Has("", v.Record(n), n-1) }
		x, e := Object(input(b, "bin"), "x", 0, read)
		if e != nil || !*x {
			t.Fatal(e)
		}
		_, e = Object(input(b, "bin"), "x", 1, read)
		want(t, e, "SCHEMA_MISMATCH")
		for i := 0; i < len(b); i++ {
			_, e = Object(input(b[:i], "bin"), "x", 0, read)
			want(t, e, "DECODE")
		}
		_, e = Object(input(append(b, 1), "bin"), "x", 0, read)
		want(t, e, "DECODE")
	}
}
func TestRetry(t *testing.T) {
	var c Cache[int]
	var calls atomic.Int32
	load := func(Loader) (*int, error) {
		if calls.Add(1) == 1 {
			return nil, errors.New("missing")
		}
		return new(int), nil
	}
	if _, e := c.Get(nil, load); e == nil {
		t.Fatal("expected failure")
	}
	var wg sync.WaitGroup
	for range 32 {
		wg.Go(func() {
			x, e := c.Get(nil, load)
			if x == nil || e != nil {
				t.Error(e)
			}
		})
	}
	wg.Wait()
	if calls.Load() != 2 {
		t.Fatal(calls.Load())
	}
}
func FuzzRead(f *testing.F) {
	f.Add([]byte("CFGB"))
	f.Add([]byte{0x81, 0xa1, 'x', 0xa1, '7'})
	f.Add([]byte(`{"x":"7"}`))
	f.Fuzz(func(t *testing.T, b []byte) {
		for _, format := range []string{"json", "bin", "messagepack"} {
			_, _ = Object(input(b, format), "x", 0, func(v Value) int64 { return Int(v.Child("x")) })
		}
	})
}
func BenchmarkRows(b *testing.B) {
	for _, n := range []int{10000, 100000} {
		data := []byte(`{"meta":{"name":"x"},"rows":[` + strings.Repeat(`{"v":"5"},`, n-1) + `{"v":"5"}]}`)
		bin := make([]byte, 16)
		copy(bin, "CFGB")
		bin[4] = 1
		bin[6] = 16
		bin = binary.AppendUvarint(bin, uint64(n))
		bin = append(bin, strings.Repeat("\x0a", n)...)
		msg := []byte("\x82\xa4meta\x81\xa4name\xa1x\xa4rows\xdd")
		msg = binary.BigEndian.AppendUint32(msg, uint32(n))
		msg = append(msg, strings.Repeat("\x81\xa1v\xa15", n)...)
		for _, l := range []Files{input(data, "json"), input(bin, "bin"), input(msg, "messagepack")} {
			b.Run(l.Format+strconv.Itoa(n), func(b *testing.B) {
				for b.Loop() {
					a, e := Rows(l, "x", 0, func(v Value) int64 { return Int(v.Child("v")) })
					if e != nil || len(a) != n || a[n-1] != 5 {
						b.Fatal(e)
					}
				}
			})
		}
	}
}

func TestInvalidWire(t *testing.T) {
	for _, b := range [][]byte{{0x81}, {0xdb, 255, 255, 255, 255}, {0xa1, 255}, {0x80, 0}} {
		_, e := Object(input(b, "messagepack"), "x", 0, Text)
		want(t, e, "DECODE")
	}
	_, e := Object(input([]byte(strings.Repeat("[", 65)+strings.Repeat("]", 65)), "json"), "x", 0, Text)
	want(t, e, "DECODE")
	_, e = Object(input([]byte{0xc1}, "messagepack"), "x", 0, Text)
	want(t, e, "UNSUPPORTED")
}

// A record's field names and delimiters are not list elements. Exercising the
// original shared-counter boundary takes only a small, synthetic payload.
func TestSeparateBudgets(t *testing.T) {
	const count = 1 << 16
	jsonRecord := `{"a":1,"b":2,"c":3,"d":4,"e":5,"f":6,"g":7,"h":8}`
	if !validSize([]byte("[" + strings.Repeat(jsonRecord+",", count-1) + jsonRecord + "]")) {
		t.Fatal("structural budget rejected wide records")
	}
	if validSize([]byte(strings.Repeat(",", maxTokens+1))) {
		t.Fatal("unbounded JSON syntax")
	}
	v := Value{path: "rows", cursor: &cursor{budget: 1, buf: []byte{0x91, 0x81, 0xa1, 'x', 0xa1, '7'}}}
	tokens := 4
	v.raw = v.unpack(0, &tokens)
	got := List(func(row Value) int64 { return Int(row.Child("x")) })(v)
	if v.err != nil || len(got) != 1 || got[0] != 7 || tokens != 0 || v.budget != 0 {
		t.Fatalf("separate budgets: %+v %v", v.cursor, got)
	}
	List(Int)(v)
	want(t, v.err, "DECODE")
	v = Value{path: "rows", cursor: &cursor{budget: 1, buf: []byte{0x91, 0xa1, '7'}}}
	tokens = 1
	v.unpack(0, &tokens)
	want(t, v.err, "DECODE")
}
