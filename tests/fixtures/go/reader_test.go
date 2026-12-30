// SPDX-License-Identifier: Apache-2.0
package sample

import (
	"encoding/json"
	"errors"
	cf "github.com/watsonsong/ConfigForge/runtime/go"
	"math"
	"os"
	cfg "sample/out/go"
	"strings"
	"testing"
	"testing/fstest"
)

func TestReader(t *testing.T) {
	for _, f := range []string{"json", "bin", "messagepack"} {
		g, err := cfg.Load(cf.Files{Root: os.DirFS("out/" + f), Format: f})
		if err != nil {
			t.Fatal(err)
		}
		row, ok := g.Widths().ByID(math.MaxUint32)
		x, present := row.Extra()
		if !ok || !present || x != 0 || row.Large() != math.MaxUint64 || row.Wide() != math.MinInt64 || row.Numbers()[0] != math.MaxUint64 {
			t.Fatal(f)
		}
	}
	got, err := cf.Rows(cf.Files{Root: os.DirFS("."), Format: "json"}, "scalar_compat", 0, func(v cf.Value) bool {
		return cf.Int(v.Child("id")) == 7 && cf.Int(v.Child("level")) == 12 && cf.Float(v.Child("ratio")) == 1.5 && cf.Bool(v.Child("enabled_text")) && !cf.Bool(v.Child("disabled_text")) && cf.Text(v.Child("name")) == "Potion" && !v.Has("nullable", nil, 0)
	})
	if err != nil || len(got) != 1 || !got[0] {
		t.Fatal(err)
	}
}
func TestSharedErrors(t *testing.T) {
	b, e := os.ReadFile("errors.json")
	if e != nil {
		t.Fatal(e)
	}
	var cases []map[string]string
	if err := json.Unmarshal(b, &cases); err != nil || len(cases) == 0 {
		t.Fatal(err)
	}
	for _, c := range cases {
		t.Run(c["name"], func(t *testing.T) {
			l := cf.Files{Root: os.DirFS("."), Format: "json"}
			n := strings.TrimSuffix(c["payload"], ".json")
			if c["operation"] == "decode" {
				n = "bad"
				b := []byte{0xc7, 0, 0}
				if c["name"] == "messagepack_non_string_map_key" {
					b = []byte{0x81, 1, 0}
				}
				l = cf.Files{Root: fstest.MapFS{"bad.msgpack": &fstest.MapFile{Data: b}}, Format: "messagepack"}
				if c["format"] == "binary" {
					t.Skip("CFGB v1 has no extension marker")
				}
			}
			_, err := cf.Object(l, n, 0, func(v cf.Value) bool {
				rows := v.Child("rows")
				if c["operation"] == "enter_index" {
					rows.Index(99)
					return false
				}
				if c["operation"] == "decode" {
					return false
				}
				x := rows.Index(0).Child(strings.TrimPrefix(c["path"], "rows[0]."))
				switch c["operation"] {
				case "enter_required_field":
				case "as_i64":
					cf.Wide(x)
				case "as_bool":
					cf.Bool(x)
				case "as_f64":
					cf.Float(x)
				case "as_string":
					cf.Text(x)
				case "read_enum_index":
					x.Enum([]string{"Other"})
				case "read_list_length":
					cf.List(cf.Int)(x)
				default:
					t.Fatal(c)
				}
				return false
			})
			var failure *cf.Error
			if !errors.As(err, &failure) || failure.Kind() != c["expected_kind"] || !strings.HasSuffix(failure.Path, c["path"]) || !strings.HasPrefix(failure.Code, "CF_RT_") {
				t.Fatalf("%v: %v", c, err)
			}
		})
	}
}
