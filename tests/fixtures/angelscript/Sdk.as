class FProbeItem
{
    uint Id = 0;
    string Name;
    int64 Price = 0;
}

class FProbeTable
{
    array<FProbeItem> Rows;

    int Count() const { return int(Rows.length()); }
    void Append(FProbeItem Row) { Rows.insertLast(Row); }
    bool TryGetItemsById(uint Id, FProbeItem&out Item) const
    {
        return ProbeFind(this, Id, Item);
    }
}

class FProbeReader
{
    string Text;
    int Pos = 0;

    void Space()
    {
        while (Pos < int(Text.length()))
        {
            string C = Text.substr(Pos, 1);
            if (C != " " && C != "\n" && C != "\r" && C != "\t")
                return;
            ++Pos;
        }
    }

    bool Take(string Token)
    {
        Space();
        if (Text.substr(Pos, Token.length()) != Token)
            return false;
        Pos += int(Token.length());
        return true;
    }

    bool ReadText(string&out Value)
    {
        if (!Take("\""))
            return false;
        int Start = Pos;
        while (Pos < int(Text.length()))
        {
            string C = Text.substr(Pos, 1);
            if (C == "\"")
            {
                Value = Text.substr(Start, Pos - Start);
                ++Pos;
                return true;
            }
            if (C == "\\" || C == "\r" || C == "\n" || C == "\t")
                return false;
            ++Pos;
        }
        return false;
    }

    string Decimal;
    bool ReadDecimal() { return ReadText(Decimal); }
    int Size() const { return int(Decimal.length()); }
    int Digit(int I) const
    {
        string Digits = "0123456789";
        for (int D = 0; D < 10; ++D)
            if (Digits.substr(D, 1) == Decimal.substr(I, 1))
                return D;
        return -1;
    }

    bool Finished()
    {
        Space();
        return Pos == int(Text.length());
    }

    bool Load(string Source, FProbeTable&out Result)
    {
        Pos = 0;
        Text = Source;
        return ProbeDecode(this, Result);
    }
}

bool CheckProbe(string Text)
{
    FProbeReader Reader;
    FProbeTable Data;
    FProbeItem Row;
    if (!Reader.Load(Text, Data) || Data.Count() != 2)
        return false;
    if (!Data.TryGetItemsById(2001, Row))
        return false;
    Row.Price = 0;
    return ProbeQueries(Data);
}
