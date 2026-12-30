// SPDX-License-Identifier: Apache-2.0
package main

import (
	"runtime/metrics"
	"sync"
	"sync/atomic"
	"testing"
)

func created() uint64 {
	s := []metrics.Sample{{Name: "/sched/goroutines-created:goroutines"}}
	metrics.Read(s)
	return s[0].Value.Uint64()
}

func TestConcurrentReadersReused(t *testing.T) {
	r := newReaders()
	defer r.close()
	start := created()
	for range 100 {
		var ready sync.WaitGroup
		ready.Add(16)
		var calls atomic.Int32
		r.parallel(func() {
			ready.Done()
			ready.Wait()
			calls.Add(1)
		})
		if n := calls.Load(); n != 16 {
			t.Fatalf("completed %d reads, expected 16", n)
		}
	}
	// Allow incidental runtime activity but reject even one new reader per round.
	if n := created() - start; n >= 100 {
		t.Fatalf("created %d goroutines during 100 rounds", n)
	}
}
