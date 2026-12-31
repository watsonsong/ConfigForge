// SPDX-License-Identifier: Apache-2.0
#include "Sdk/Tables.as"

int main()
{
    FDemoGameData Data;
    string Error;
    if (!Data.LoadJson("Json", Error)) { print(Error); return 1; }
    FDemoWidthsRow Row;
    if (!Data.Widths.TryGetById(4294967295, Row) || !Row.HasExtra || Row.Extra != 0
        || Row.Small != -2147483647 - 1 || Row.Natural != -5
        || Row.Wide != -9223372036854775807 - 1 || Row.Large != ~uint64(0)
        || Row.Numbers[0] != ~uint64(0)) return 2;
    if (!Data.Widths.TryGetByLimits(Row.Wide, Row.Large, Row) || Row.Id != 4294967295
        || Data.Widths.GetByExtra(0).length() != 1) return 5;
    FDemoWidthsRow Duplicate = Row;
    Duplicate.Id = 42;
    if (Data.Widths.Insert(Duplicate) == "" || Data.Widths.TryGetById(42, Duplicate)
        || Data.Widths.GetByExtra(0).length() != 1) return 6;
    if (Data.LoadJson("Overflow", Error) || Error.findFirst("widths[0].numbers[0]") < 0) return 3;
    if (!Data.LoadJson("Absent", Error) || !Data.Widths.TryGetById(4294967295, Row)
        || Row.HasExtra || Data.Widths.GetByExtra(0).length() != 0 || Row.Numbers.length() != 0) return 4;
    print("PASS: signed and unsigned limits, array overflow, optional zero and absence\n");
    return 0;
}
