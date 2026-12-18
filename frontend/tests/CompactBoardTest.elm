module CompactBoardTest exposing (suite)

import Dict
import Expect
import Test exposing (Test, describe, test)
import Test.Html.Query as Query
import Test.Html.Selector as Selector
import Types exposing (MatchV)
import View.Board exposing (previewNode)
import View.Pools exposing (poolMatrix)


pending : MatchV
pending =
    { id = "m1"
    , teamA = "a"
    , teamB = "b"
    , status = "Pending"
    , court = Nothing
    , doneOrder = Nothing
    , pointsA = 0
    , pointsB = 0
    , pool = Just "p1"
    , sets = []
    , conceded = False
    , irregular = False
    , startedAt = Nothing
    }


names : Dict.Dict String String
names =
    Dict.fromList [ ( "a", "Les Rapaces du Lac" ), ( "b", "Les Aigles" ) ]


suite : Test
suite =
    describe "compact board and pools"
        [ test "pool grid columns are numbered instead of truncated names" <|
            \_ ->
                poolMatrix names [] [ "a", "b" ]
                    |> Query.fromHtml
                    |> Query.findAll [ Selector.tag "th", Selector.text "2" ]
                    |> Query.count (Expect.equal 1)
        , test "pool grid rows carry the number and the full name" <|
            \_ ->
                poolMatrix names [] [ "a", "b" ]
                    |> Query.fromHtml
                    |> Query.has [ Selector.containing [ Selector.text "1 · Les Rapaces du Lac" ] ]
        , test "launch buttons of an upcoming match only show on hover" <|
            \_ ->
                previewNode [ ( 2, "c2" ) ] "c1" names "10h30" pending
                    |> Query.fromHtml
                    |> Query.find [ Selector.class "hover-actions" ]
                    |> Query.has [ Selector.containing [ Selector.text "▶ T2" ] ]
        ]
