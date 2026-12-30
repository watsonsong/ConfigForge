// SPDX-License-Identifier: Apache-2.0
package forge

import (
	"math"
	"strconv"
	"unicode/utf8"
)

func (v Value) be(n int) uint64 {
	var x uint64
	for _, b := range v.take(uint64(n)) {
		x = x<<8 | uint64(b)
	}
	return x
}

// Only the named payload subset written by the ConfigForge exporter.
func (v Value) unpack(depth int, tokens *int) any {
	if depth > 64 || *tokens <= 0 || len(v.buf) == 0 {
		v.fail("DECODE")
		return nil
	}
	*tokens--
	t := v.be(1)
	var n uint64
	var kind byte
	switch {
	case t >= 0xa0 && t <= 0xbf:
		kind = 's'
		n = t & 31
	case t >= 0x80 && t <= 0x8f:
		kind = 'm'
		n = t & 15
	case t >= 0x90 && t <= 0x9f:
		kind = 'a'
		n = t & 15
	case t >= 0xd9 && t <= 0xdb:
		kind = 's'
		n = v.be(1 << (t - 0xd9))
	case t == 0xdc || t == 0xdd:
		kind = 'a'
		n = v.be(2 << (t - 0xdc))
	case t == 0xde || t == 0xdf:
		kind = 'm'
		n = v.be(2 << (t - 0xde))
	case t == 0xcb:
		return strconv.FormatFloat(math.Float64frombits(v.be(8)), 'g', -1, 64)
	default:
		v.fail("UNSUPPORTED")
		return nil
	}
	if kind == 's' {
		b := v.take(n)
		if !utf8.Valid(b) {
			v.fail("DECODE")
		}
		return string(b)
	}
	if n > uint64(*tokens) || n > maxCount || n > uint64(len(v.buf)) {
		v.fail("DECODE")
		return nil
	}
	if kind == 'a' {
		a := make([]any, 0, min(n, 128<<10))
		for ; n > 0 && v.err == nil; n-- {
			a = append(a, v.unpack(depth+1, tokens))
		}
		return a
	}
	m := map[string]any{}
	for ; n > 0 && v.err == nil; n-- {
		k, ok := v.unpack(depth+1, tokens).(string)
		if !ok {
			v.fail("DECODE")
			break
		}
		m[k] = v.unpack(depth+1, tokens)
	}
	return m
}
