#include "Sdk.as"
#include "Probe.as"
#include "Queries.as"
// Entry point for the SDK's asrun, outside Unreal.
int main()
{
    file Input;
    if (Input.open("missing.json", "r") >= 0)
        return 1;
    if (Input.open("original.json", "r") < 0)
        return 2;
    string Text = Input.readString(Input.getSize());
    Input.close();
    if (!CheckProbe(Text))
        return 3;
    for (int I = 0; I < 6; ++I)
    {
        if (Input.open("bad" + I + ".json", "r") < 0)
            return 4;
        string Broken = Input.readString(Input.getSize());
        Input.close();
        FProbeReader Reader;
        FProbeTable Data;
        if (Reader.Load(Broken, Data) || Data.Rows.length() != 0 || !Reader.Load(Text, Data))
            return 10 + I;
    }
    if (Input.open("Content/Probe/items.json", "r") < 0)
        return 20;
    FProbeReader Updated;
    FProbeTable Items;
    FProbeItem Item;
    if (!Updated.Load(Input.readString(Input.getSize()), Items)
        || !Items.TryGetItemsById(2001, Item) || Item.Price != 6)
        return 21;
    Input.close();
    print("PASS: file, re-export 5 -> 6, UTF-8, uint32, int64, copy, miss, six corruptions and retry\n");
    return 0;
}
