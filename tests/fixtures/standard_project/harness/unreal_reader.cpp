// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

#include "reference_game_config.h"
#include <cassert>

using namespace ReferenceGameConfig;

struct Reader final : IConfigForgeRuntimeDataReader {
    int64 Ordinal = 0;
    bool Equipment = false;
    int Depth = 0;

    void EnterIndex(int64) override { assert(false); }
    int64 AsInt64() const override { return 37; }
    double AsDouble() const override { return 0; }
    bool AsBool() const override { return false; }
    FString AsString() const override { return "Slash"; }
    void EnterRequiredField(const TCHAR*) override { ++Depth; }
    bool EnterOptionalField(const TCHAR* Name) override {
        const FString Field(Name);
        const bool Present = Equipment
            ? Field == "attributes" || Field == "skill" || Field == "max_health"
            : Field == "stack";
        if (Present) ++Depth;
        return Present;
    }
    void ExitField() override { assert(Depth > 0); --Depth; }
    int64 ReadEnumIndex(const TArray<FString>& Variants) override {
        assert(Variants.Num() == 3);
        assert(Variants[0] == "story" && Variants[1] == "side" && Variants[2] == "daily");
        return Ordinal;
    }
    int64 ReadRowCount() override { return 1; }
    int64 ReadListLength() override { return 0; }
};

int main() {
    for (int64 Ordinal : {-1, 0, 1, 2, 3}) {
        Reader Input;
        Input.Ordinal = Ordinal;
        const auto Quest = FQuestsRow::ReadQuestsRow(Input);
        assert(Quest.IsOk() == (Ordinal >= 0 && Ordinal < 3));
        if (Quest.IsOk()) {
            assert(static_cast<int64>(Quest.Value.QuestType) == Ordinal);
            assert(Input.Depth == 0);
        }
    }
    Reader Input;
    const auto Material = FItemsRow::ReadItemsRow(Input);
    assert(Material.IsOk() && Input.Depth == 0);
    assert(Material.Value.Stack.GetValue().MaxStack == 37);
    assert(!Material.Value.Attributes.IsSet() && !Material.Value.Skill.IsSet());
    Input.Equipment = true;
    const auto Weapon = FItemsRow::ReadItemsRow(Input);
    assert(Weapon.IsOk() && Input.Depth == 0);
    assert(!Weapon.Value.Stack.IsSet());
    assert(Weapon.Value.Attributes.GetValue().MaxHealth.GetValue() == 37);
    assert(Weapon.Value.Skill.GetValue().SkillAsset == "Slash");
}
