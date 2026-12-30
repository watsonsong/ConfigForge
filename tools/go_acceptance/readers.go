// SPDX-License-Identifier: Apache-2.0
package main

import "sync"

// Keep race-detector bookkeeping for goroutine creation out of the load loop.
// A channel per reader guarantees that every reader participates exactly once.
type readers struct {
	jobs [16]chan func()
	done sync.WaitGroup
	exit sync.WaitGroup
}

func newReaders() *readers {
	r := new(readers)
	for i := range r.jobs {
		jobs := make(chan func())
		r.jobs[i] = jobs
		r.exit.Go(func() {
			for fn := range jobs {
				fn()
				r.done.Done()
			}
		})
	}
	return r
}

// The driver calls parallel and close sequentially.
func (r *readers) parallel(fn func()) {
	r.done.Add(len(r.jobs))
	for _, jobs := range r.jobs {
		jobs <- fn
	}
	r.done.Wait()
}

func (r *readers) close() {
	for _, jobs := range r.jobs {
		close(jobs)
	}
	r.exit.Wait()
}
