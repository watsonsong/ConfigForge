// SPDX-License-Identifier: Apache-2.0
//go:build !darwin && !linux

package main

func currentRSS() int64 { return -1 }
