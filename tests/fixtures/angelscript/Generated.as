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
    array<FItemsRow> ByName = Data.Items.GetByName("铁矿石");
    if (ByName.length() != 1 || ByName[0].Id != 2001) return 46;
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
    array<string> Bad = {"BadTail", "BadMeta", "BadRows", "BadLast"};
    for (uint I = 0; I < Bad.length(); ++I)
    {
        if (Data.LoadJson(Bad[I], Error) || Error == "") return 35;
        if (!Data.Items.TryGetById(2001, Item) || Item.Price != 5 || Data.Items.TryGetById(2002, Item)) return 36;
    }
    if (!Data.LoadJson("Stream", Error)) { print(Error); return 37; }
    if (!Data.Items.TryGetById(2001, Item) || Item.Price != 7
        || Item.Name.substr(Item.Name.length() - 3) != "矿" || Item.Name.findFirst("铁") < 0) return 38;
    if (!Data.Items.TryGetById(2002, Item) || Item.Price != 8) return 39;
    FGameData Copy = Data;
    Item.Id = 2003;
    if (Copy.Items.Insert(Item) != "" || Data.Items.TryGetById(2003, Item)) return 41;
    if (!Data.LoadJson("Empty", Error) || Data.Items.TryGetById(2001, Item)) return 40;
    // Resize repeatedly, then exercise both duplicate and missing keys.
    for (uint I = 1; I <= 257; ++I)
    {
        Item.Id = I;
        Item.Price = I * 2;
        if (Data.Items.Insert(Item) != "") return 42;
    }
    if (Data.Items.Insert(Item) == "") return 43;
    Copy = Data;
    for (uint I = 1; I <= 257; ++I)
        if (!Copy.Items.TryGetById(I, Item) || Item.Price != int64(I * 2)) return 44;
    if (Copy.Items.TryGetById(258, Item)) return 45;
    print("PASS: streaming JSON, chunk boundaries, reload, copy, miss, failure isolation and retry\n");
    return 0;
}
