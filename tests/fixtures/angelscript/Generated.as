// Compile the generated SDK profile unchanged. P1 callers supply rows.
#include "Sdk/Tables.as"
#include "Sdk.as"
#include "Probe.as"
#include "Queries.as"

int main()
{
    file Input;
    if (Input.open("Content/Probe/items.json", "r") < 0)
        return 1;
    FProbeReader Reader;
    FProbeTable Parsed;
    if (!Reader.Load(Input.readString(Input.getSize()), Parsed))
        return 2;
    Input.close();

    FItemsTable Data;
    for (int I = 0; I < Parsed.Count(); ++I)
    {
        FItemsRow Row;
        Row.Id = Parsed.Rows[I].Id;
        Row.Name = Parsed.Rows[I].Name;
        Row.Price = Parsed.Rows[I].Price;
        Data.Rows.insertLast(Row);
    }
    FItemsRow Item;
    if (!Data.TryGetById(2001, Item) || Item.Price != 6 || Item.Name != "铁矿石")
        return 3;
    Item.Price = 0;
    if (!Data.TryGetById(2001, Item) || Item.Price != 6)
        return 4;
    if (!Data.TryGetById(4294967295, Item) || Item.Price != 9007199254740993)
        return 5;
    if (Data.TryGetById(0, Item) || Item.Id != 0 || Item.Price != 0 || Item.Name != "")
        return 6;
    print("PASS: generated SDK declarations, lookup, copy and miss\n");
    return 0;
}
