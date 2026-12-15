module AddCourtButtonTest exposing (suite)

import Test exposing (Test, describe, test)
import Test.Html.Event as Event
import Test.Html.Query as Query
import Test.Html.Selector as Selector
import Types exposing (Msg(..))
import View.Board exposing (addCourtButton)


suite : Test
suite =
    describe "addCourtButton"
        [ test "is offered during the pool phase" <|
            \_ ->
                addCourtButton "PoolPhase"
                    |> Query.fromHtml
                    |> Query.has [ Selector.tag "button", Selector.text "+ Terrain" ]
        , test "is offered during the bracket phase" <|
            \_ ->
                addCourtButton "BracketPhase"
                    |> Query.fromHtml
                    |> Query.has [ Selector.tag "button", Selector.text "+ Terrain" ]
        , test "is not offered once the tournament is over" <|
            \_ ->
                addCourtButton "Done"
                    |> Query.fromHtml
                    |> Query.hasNot [ Selector.tag "button" ]
        , test "clicking it asks for a new court" <|
            \_ ->
                addCourtButton "PoolPhase"
                    |> Query.fromHtml
                    |> Event.simulate Event.click
                    |> Event.expect AddCourt
        ]
