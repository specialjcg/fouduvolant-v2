module LateTeamTest exposing (suite)

import Html.Attributes
import Test exposing (Test, describe, test)
import Test.Html.Query as Query
import Test.Html.Selector as Selector
import View.Teams exposing (newTeamForm)


pools : List { id : String, name : String, teams : List String }
pools =
    [ { id = "p1", name = "Poule A", teams = [] } ]


draft : String -> { name : String, player1 : String, player2 : String, pool : String }
draft pool =
    { name = "Retard", player1 = "", player2 = "", pool = pool }


suite : Test
suite =
    describe "registering a team once the pools are launched"
        [ test "the organiser picks the pool of a late team" <|
            \_ ->
                newTeamForm (draft "") pools
                    |> Query.fromHtml
                    |> Query.find [ Selector.tag "select" ]
                    |> Query.has [ Selector.containing [ Selector.text "Poule A" ] ]
        , test "no pool is asked while preparing" <|
            \_ ->
                newTeamForm (draft "") []
                    |> Query.fromHtml
                    |> Query.hasNot [ Selector.tag "select" ]
        , test "a late team cannot be added before its pool is chosen" <|
            \_ ->
                newTeamForm (draft "") pools
                    |> Query.fromHtml
                    |> Query.find [ Selector.tag "button" ]
                    |> Query.has [ Selector.attribute (Html.Attributes.disabled True) ]
        , test "a late team with its pool chosen can be added" <|
            \_ ->
                newTeamForm (draft "p1") pools
                    |> Query.fromHtml
                    |> Query.find [ Selector.tag "button" ]
                    |> Query.has [ Selector.attribute (Html.Attributes.disabled False) ]
        ]
