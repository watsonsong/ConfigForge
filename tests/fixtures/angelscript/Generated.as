// No hand-written reader or row construction. Both files come from ConfigForge.
#include "Sdk/Tables.as"

int main()
{
    FGameData Data;
    FItemsRow Item;
    string Error;
    if (!Data.LoadJson("Original", Error)) { print(Error); return 1; }
    if (!Data.Items.TryGetById(2001, Item) || Item.Price != 5) return 2;
    if (!Data.LoadJson("Content/Probe/", Error)) { print(Error); return 3; }
    if (!Data.Items.TryGetById(2001, Item) || Item.Price != 6 || Item.Name != "铁矿石") return 4;
    Item.Price = 0;
    if (!Data.Items.TryGetById(2001, Item) || Item.Price != 6) return 5;
    if (!Data.Items.TryGetById(4294967295, Item) || Item.Price != 9007199254740993) return 6;
    if (Data.Items.TryGetById(0, Item) || Item.Id != 0 || Item.Price != 0 || Item.Name != "") return 7;
    for (int I = 0; I < 13; ++I)
    {
        if (Data.LoadJson("Invalid" + I, Error) || Error == "") return 10 + I;
        if (!Data.Items.TryGetById(2001, Item) || Item.Price != 6) return 20 + I;
    }
    if (!Data.LoadJson("Escaped", Error) || !Data.Items.TryGetById(2001, Item) || Item.Name != "铁矿石🪨") return 34;
    if (!Data.LoadJson("Original", Error) || Error != "") return 30;
    print("PASS: automatic JSON loading, reload, copy, miss, failure isolation and retry\n");
    return 0;
}
