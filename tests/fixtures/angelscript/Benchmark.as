// SPDX-License-Identifier: Apache-2.0
#include "Sdk/Tables.as"

// The host times each batch between these barriers with a monotonic clock.
void Barrier(const string &in Label)
{
    print(Label + "\n");
    getInput();
}

int main()
{
    FGameData Data;
    string Error;
    FItemsRow Item;
    Barrier("ready");
    if (!Data.LoadJson("Content/Probe", Error)) { print(Error); return 1; }
    Barrier("load");

    // Visit each id once per batch. 7919 and 100000 are coprime.
    for (uint Round = 0; Round < 11; ++Round)
    {
        uint64 Sum = 0;
        for (uint I = 0; I < 100000; ++I)
        {
            uint Id = 1 + (I * 7919 + Round) % 100000;
            if (!Data.Items.TryGetById(Id, Item) || Item.Id != Id) return 2;
            Sum += Item.Id;
        }
        if (Sum != 5000050000) return 3;
        Barrier("unique");
        for (uint I = 0; I < 100000; ++I)
        {
            uint Id = 1 + (I * 7919 + Round) % 100000;
            if (!Data.Items.TryGetByPriceId(Id % 1000, Id, Item) || Item.Id != Id) return 4;
        }
        Barrier("composite");
        for (uint I = 0; I < 100000; ++I)
            if (Data.Items.TryGetById(100001 + I, Item) || Item.Id != 0) return 5;
        Barrier("miss");
        for (uint I = 0; I < 1000; ++I)
        {
            array<FItemsRow> Group = Data.Items.GetByPrice(I);
            if (Group.length() != 100 || Group[0].Price != int64(I) || Group[99].Id != Group[0].Id + 99000)
                return 6;
        }
        Barrier("group");
    }
    print("PASS\n");
    return 0;
}
