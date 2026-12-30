// SPDX-License-Identifier: Apache-2.0
// Package forge reads ConfigForge tables using generated field decoders.
package forge

import (
	"bytes"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"io"
	"io/fs"
	"math"
	"strconv"
	"strings"
	"sync"
	"unicode/utf8"
)

const Contract = "1.0"
const SupportedContract = "^1.0"
const AdapterVersion = "0.1.0"
const Distribution = "source-module"
const MessagePackSupport = "limited"
const maxFile = 128 << 20

// The decoded element budget counts rows and list members. Named encodings
// also carry keys and delimiters, which have a separate parsing budget.
const maxCount = 1 << 20
const maxTokens = 4 << 20

type Error struct {
	Code, Path string
	Cause      error
}

func (e *Error) Kind() string {
	return map[string]string{"CF_RT_IO": "Io", "CF_RT_DECODE": "Decode", "CF_RT_SCHEMA_MISMATCH": "SchemaMismatch", "CF_RT_TYPE_MISMATCH": "TypeMismatch", "CF_RT_NOT_FOUND": "NotFound", "CF_RT_UNSUPPORTED": "Unsupported", "CF_RT_INVALID_PATH": "InvalidPath"}[e.Code]
}
func (e *Error) Error() string {
	if e.Cause == nil {
		return e.Code + " at " + e.Path
	}
	return fmt.Sprintf("%s at %s: %v", e.Code, e.Path, e.Cause)
}
func (e *Error) Unwrap() error { return e.Cause }
func Duplicate(path string) error {
	return &Error{"CF_RT_DECODE", path, fmt.Errorf("duplicate unique key")}
}

type Loader interface {
	Open(string) ([]byte, string, error)
}
type Files struct {
	Root   fs.FS
	Format string
}

func (l Files) Open(name string) ([]byte, string, error) {
	if !fs.ValidPath(name) || strings.ContainsAny(name, "/:\\") || name == "." {
		return nil, "", &Error{"CF_RT_INVALID_PATH", name, nil}
	}
	ext := map[string]string{"json": "json", "bin": "bin", "messagepack": "msgpack"}[l.Format]
	if ext == "" {
		return nil, "", &Error{"CF_RT_UNSUPPORTED", name, nil}
	}
	f, e := l.Root.Open(name + "." + ext)
	if e != nil {
		return nil, "", &Error{"CF_RT_IO", name, e}
	}
	defer f.Close()
	b, e := io.ReadAll(io.LimitReader(f, maxFile+1))
	if e != nil {
		return nil, "", &Error{"CF_RT_IO", name, e}
	}
	return b, l.Format, nil
}

type cursor struct {
	buf    []byte
	bin    bool
	err    error
	budget int
}
type Value struct {
	*cursor
	raw  any
	path string
}

func (v Value) fail(code string) {
	if v.err == nil {
		v.err = &Error{"CF_RT_" + code, v.path, nil}
	}
}
func (v Value) take(n uint64) []byte {
	if n > uint64(len(v.buf)) {
		v.fail("DECODE")
		return nil
	}
	b := v.buf[:n]
	v.buf = v.buf[n:]
	return b
}
func (v Value) count() uint64 {
	n, k := binary.Uvarint(v.buf)
	if k <= 0 {
		v.fail("DECODE")
		return 0
	}
	v.buf = v.buf[k:]
	return n
}
func (v Value) Record(n int) []byte {
	if v.bin {
		return v.take(uint64((n + 7) / 8))
	}
	if _, ok := v.raw.(map[string]any); !ok {
		v.fail("TYPE_MISMATCH")
	}
	return nil
}
func (v Value) Has(k string, b []byte, i int) bool {
	if v.bin {
		return i/8 < len(b) && b[i/8]&(1<<(i%8)) != 0
	}
	m, _ := v.raw.(map[string]any)
	return m[k] != nil
}
func (v Value) Child(k string) Value {
	v.path += "." + k
	if !v.bin {
		m, _ := v.raw.(map[string]any)
		v.raw = m[k]
		if v.raw == nil {
			v.fail("NOT_FOUND")
		}
	}
	return v
}
func Text(v Value) string {
	if v.bin {
		b := v.take(v.count())
		if !utf8.Valid(b) {
			v.fail("DECODE")
		}
		return string(b)
	}
	s, ok := v.raw.(string)
	if !ok {
		v.fail("TYPE_MISMATCH")
	}
	return s
}
func scalar(v Value) string {
	if n, ok := v.raw.(json.Number); ok {
		return string(n)
	}
	return Text(v)
}
func Wide(v Value) int64 {
	x, e := strconv.ParseInt(scalar(v), 10, 64)
	if e != nil {
		v.fail("DECODE")
	}
	return x
}
func Unsigned(v Value) uint64 {
	x, e := strconv.ParseUint(scalar(v), 10, 64)
	if e != nil {
		v.fail("DECODE")
	}
	return x
}
func Int(v Value) int64 {
	if !v.bin {
		return Wide(v)
	}
	u := v.count()
	if u > 18014398509481982 {
		v.fail("DECODE")
	}
	return int64(u>>1) ^ -int64(u&1)
}
func Int32(v Value) int32 {
	x := Int(v)
	if int64(int32(x)) != x {
		v.fail("DECODE")
	}
	return int32(x)
}
func Uint32(v Value) uint32 {
	x := Int(v)
	if int64(uint32(x)) != x {
		v.fail("DECODE")
	}
	return uint32(x)
}
func Float(v Value) float64 {
	var x float64
	if v.bin {
		b := v.take(8)
		if b == nil {
			return 0
		}
		x = math.Float64frombits(binary.LittleEndian.Uint64(b))
	} else {
		var e error
		x, e = strconv.ParseFloat(scalar(v), 64)
		if e != nil {
			v.fail("DECODE")
		}
	}
	if math.IsNaN(x) || math.IsInf(x, 0) {
		v.fail("TYPE_MISMATCH")
	}
	return x
}
func Component(v Value) int32 {
	x := Float(v)
	if float64(int32(x)) != x {
		v.fail("TYPE_MISMATCH")
	}
	return int32(x)
}
func Color(v Value) [4]float64 {
	return [4]float64{Float(v.Child("r")), Float(v.Child("g")), Float(v.Child("b")), Float(v.Child("a"))}
}
func Bool(v Value) bool {
	if v.bin {
		b := v.take(1)
		if b == nil {
			return false
		}
		if b[0] > 1 {
			v.fail("DECODE")
		}
		return b[0] == 1
	}
	switch v.raw {
	case true, "1", "true", json.Number("1"):
		return true
	case false, "0", "false", json.Number("0"):
		return false
	}
	v.fail("DECODE")
	return false
}
func (v Value) Enum(names []string) int {
	if v.bin {
		i := v.count()
		if i < uint64(len(names)) {
			return int(i)
		}
	} else {
		for i, s := range names {
			if v.raw == s {
				return i
			}
		}
	}
	v.fail("DECODE")
	return 0
}
func Copy[T any](a []T) []T { return append([]T(nil), a...) }
func List[T any](read func(Value) T) func(Value) []T {
	return func(v Value) []T {
		a, ok := v.raw.([]any)
		n := uint64(len(a))
		if v.bin {
			n = v.count()
		} else if !ok {
			v.fail("TYPE_MISMATCH")
		}
		if n > uint64(v.budget) {
			v.fail("DECODE")
			return nil
		}
		v.budget -= int(n)
		var result []T
		// Do not reserve a huge slice based only on a malformed wire length.
		if n > 0 && v.err == nil {
			capacity := min(int(n), 128<<10)
			if v.bin {
				capacity = min(capacity, len(v.buf))
			}
			result = make([]T, 0, capacity)
		}
		for i := 0; i < int(n) && v.err == nil; i++ {
			c := v
			c.path += fmt.Sprintf("[%d]", i)
			if !v.bin {
				c.raw = a[i]
			}
			result = append(result, read(c))
		}
		return result
	}
}
func open(l Loader, name string, rev uint64) (Value, error) {
	b, f, e := l.Open(name)
	v := Value{&cursor{budget: maxCount}, nil, name}
	if e != nil {
		return v, e
	}
	if len(b) > maxFile {
		v.fail("DECODE")
		return v, v.err
	}
	switch f {
	case "bin":
		v.bin = true
		if len(b) < 16 || string(b[:4]) != "CFGB" {
			v.fail("DECODE")
		} else if binary.LittleEndian.Uint16(b[4:]) != 1 || binary.LittleEndian.Uint16(b[6:]) != 16 || binary.LittleEndian.Uint64(b[8:]) != rev {
			v.fail("SCHEMA_MISMATCH")
		} else {
			v.buf = b[16:]
		}
	case "json":
		d := json.NewDecoder(bytes.NewReader(b))
		d.UseNumber()
		if !validSize(b) || !utf8.Valid(b) || d.Decode(&v.raw) != nil || d.Decode(new(any)) != io.EOF {
			v.fail("DECODE")
		}
	case "messagepack":
		v.buf = b
		tokens := maxTokens
		v.raw = v.unpack(0, &tokens)
		if len(v.buf) != 0 {
			v.fail("DECODE")
		}
	default:
		v.fail("UNSUPPORTED")
	}
	return v, v.err
}
func Object[T any](l Loader, n string, r uint64, read func(Value) T) (*T, error) {
	v, e := open(l, n, r)
	if e != nil {
		return nil, e
	}
	x := read(v)
	if len(v.buf) != 0 {
		v.fail("DECODE")
	}
	if v.err != nil {
		return nil, v.err
	}
	return &x, nil
}
func Rows[T any](l Loader, n string, r uint64, read func(Value) T) ([]T, error) {
	a, e := Object(l, n, r, func(v Value) []T {
		if !v.bin {
			if Text(v.Child("meta").Child("name")) != n {
				v.fail("SCHEMA_MISMATCH")
			}
			v = v.Child("rows")
		}
		return List(read)(v)
	})
	if e != nil {
		return nil, e
	}
	return *a, nil
}

type call[T any] struct {
	done   chan struct{}
	result *T
	err    error
}
type Cache[T any] struct {
	mu      sync.Mutex
	current *call[T]
}

func (c *Cache[T]) Get(l Loader, load func(Loader) (*T, error)) (*T, error) {
	c.mu.Lock()
	if a := c.current; a != nil {
		c.mu.Unlock()
		<-a.done
		return a.result, a.err
	}
	a := &call[T]{done: make(chan struct{})}
	c.current = a
	c.mu.Unlock()
	a.result, a.err = load(l)
	c.mu.Lock()
	if a.err != nil {
		c.current = nil
	}
	close(a.done)
	c.mu.Unlock()
	return a.result, a.err
}

// Bound structural tokens before encoding/json allocates the object graph.
// Syntax validation remains the decoder's responsibility.
func validSize(data []byte) bool {
	depth, count := 0, 0
	quoted := false
	for i := 0; i < len(data); i++ {
		c := data[i]
		if quoted {
			if c == 92 {
				i++
			} else if c == '"' {
				quoted = false
			}
			continue
		}
		switch c {
		case '"':
			quoted = true
		case '[', '{':
			depth++
			count++
		case ']', '}':
			depth--
		case ',', ':':
			count++
		}
		if depth > 64 || count > maxTokens {
			return false
		}
	}
	return true
}

// Index addresses a named-format array. Sequential binary data uses List.
func (v Value) Index(i int) Value {
	v.path += fmt.Sprintf("[%d]", i)
	if v.bin {
		v.fail("UNSUPPORTED")
		return v
	}
	a, ok := v.raw.([]any)
	if !ok {
		v.fail("TYPE_MISMATCH")
	} else if i < 0 || i >= len(a) {
		v.fail("NOT_FOUND")
	} else {
		v.raw = a[i]
	}
	return v
}
