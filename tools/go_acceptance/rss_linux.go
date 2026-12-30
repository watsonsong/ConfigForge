// SPDX-License-Identifier: Apache-2.0
package main

import (
	"fmt"
	"os"
)

func currentRSS() int64 {
	data, err := os.ReadFile("/proc/self/statm")
	if err != nil {
		return -1
	}
	var total, resident int64
	if _, err := fmt.Sscan(string(data), &total, &resident); err != nil {
		return -1
	}
	return resident * int64(os.Getpagesize())
}
