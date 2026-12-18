// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

#include "reference_game_config.h"
#include <cassert>

using namespace ReferenceGameConfig;

struct Reader final : IConfigForgeRuntimeDataReader {
    int64 Ordinal = 0;
    bool Equipment = false;
    bool EmptyCosts = false;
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
            : Field == "stack" || (EmptyCosts && Field == "costs");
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
    FGameData Data{};
    FItemsRow Item{};
    Item.Id = 2001;
    Data.Items.Rows.Add(Item);
    Data.Items.ById.Add(2001, 0);
    FQuestCost Cost{};
    Data.ClassLevels.Rows.Add(FClassLevelsRow{});
    Data.ClassLevels.ByClassLevel.Add(FClassLevelsByClassLevelKey{2, 1}, 0);
    assert(Cost.LookupClassLevel(Data) == nullptr);
    Cost.RequiredClassId = 2;
    assert(Cost.LookupClassLevel(Data) == nullptr);
    Cost.RequiredLevel = 1;
    assert(Cost.LookupClassLevel(Data) == &Data.ClassLevels.Rows[0]);
    Data.LootPools.Rows.Add(FLootPoolsRow{});
    Data.LootPools.ByPoolEntry.Add(FLootPoolsByPoolEntryKey{2, 1}, 0);
    Cost.OriginKind = 1;
    Cost.OriginStep = 1;
    assert(!Cost.LookupOrigin(Data).IsSet());
    Cost.OriginId = 2;
    const auto FirstOrigin = Cost.LookupOrigin(Data);
    assert(FirstOrigin.IsSet() && FirstOrigin.GetValue().ClassLevels == &Data.ClassLevels.Rows[0] && !FirstOrigin.GetValue().LootPools);
    Cost.OriginKind = 2;
    const auto SecondOrigin = Cost.LookupOrigin(Data);
    assert(SecondOrigin.IsSet() && SecondOrigin.GetValue().LootPools == &Data.LootPools.Rows[0] && !SecondOrigin.GetValue().ClassLevels);
    Cost.OriginKind = 99;
    assert(!Cost.LookupOrigin(Data).IsSet());
    Cost.ItemId = 2001;
    assert(Cost.LookupItemId(Data) == &Data.Items.Rows[0]);
    assert(!Cost.LookupScopeId(Data).IsSet());
    Data.Classes.Rows.Add(FClassesRow{});
    Data.Classes.ById.Add(2, 0);
    Data.RarityLevels.Rows.Add(FRarityLevelsRow{});
    Data.RarityLevels.ById.Add(2, 0);
    Cost.ScopeId = 2;
    Cost.Scope = ECostScope::Profession;
    const auto Profession = Cost.LookupScopeId(Data);
    assert(Profession.IsSet() && Profession.GetValue().Classes == &Data.Classes.Rows[0] && !Profession.GetValue().RarityLevels);
    Cost.Scope = ECostScope::Rarity;
    const auto Rarity = Cost.LookupScopeId(Data);
    assert(Rarity.IsSet() && Rarity.GetValue().RarityLevels == &Data.RarityLevels.Rows[0] && !Rarity.GetValue().Classes);
    Cost.Scope = static_cast<ECostScope>(99);
    assert(!Cost.LookupScopeId(Data).IsSet());
    Cost.ItemId = 404;
    assert(Cost.LookupItemId(Data) == nullptr);
    for (bool Present : {false, true}) {
        Reader Input;
        Input.EmptyCosts = Present;
        const auto Quest = FQuestsRow::ReadQuestsRow(Input);
        assert(Quest.IsOk() && Quest.Value.Costs.IsSet() == Present);
        if (Present) assert(Quest.Value.Costs.GetValue().Num() == 0);
    }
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
