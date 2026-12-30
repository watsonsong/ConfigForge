// SPDX-License-Identifier: Apache-2.0
package main

/*
#include <mach/mach.h>
static long long residentBytes(void) {
    mach_task_basic_info_data_t info;
    mach_msg_type_number_t n = MACH_TASK_BASIC_INFO_COUNT;
    if (task_info(mach_task_self(), MACH_TASK_BASIC_INFO, (task_info_t)&info, &n) != KERN_SUCCESS)
        return -1;
    return info.resident_size;
}
*/
import "C"

func currentRSS() int64 { return int64(C.residentBytes()) }
