module DangerConfirmTest exposing (suite)

import Expect
import Test exposing (Test, describe, test)
import Test.Html.Event as Event
import Test.Html.Query as Query
import Test.Html.Selector as Selector
import Types exposing (Danger(..), Msg(..))
import View.DangerConfirm exposing (dangerAction, dangerModal)
import View.List exposing (tournamentRow)


springCup : Types.Summary
springCup =
    { id = "t-1", name = "Coupe de printemps", phase = "Draft" }


suite : Test
suite =
    describe "destructive actions ask for confirmation"
        [ test "the ✕ of a tournament asks before deleting it" <|
            \_ ->
                tournamentRow springCup
                    |> Query.fromHtml
                    |> Query.find [ Selector.tag "button", Selector.containing [ Selector.text "✕" ] ]
                    |> Event.simulate Event.click
                    |> Event.expect (AskDanger (DeleteTournamentDanger springCup))
        , test "the confirmation names the tournament to delete" <|
            \_ ->
                dangerModal (Just (DeleteTournamentDanger springCup))
                    |> Query.fromHtml
                    |> Query.has [ Selector.text "Coupe de printemps" ]
        , test "nothing is shown when no action awaits confirmation" <|
            \_ ->
                dangerModal Nothing
                    |> Query.fromHtml
                    |> Query.hasNot [ Selector.tag "button" ]
        , test "confirming runs the action" <|
            \_ ->
                dangerModal (Just (DeleteTournamentDanger springCup))
                    |> Query.fromHtml
                    |> Query.find [ Selector.tag "button", Selector.class "danger" ]
                    |> Event.simulate Event.click
                    |> Event.expect ConfirmDanger
        , test "cancelling drops the action" <|
            \_ ->
                dangerModal (Just (DeleteTournamentDanger springCup))
                    |> Query.fromHtml
                    |> Query.find [ Selector.tag "button", Selector.containing [ Selector.text "Annuler" ] ]
                    |> Event.simulate Event.click
                    |> Event.expect CancelDanger
        , test "a confirmed deletion deletes that tournament" <|
            \_ ->
                dangerAction (DeleteTournamentDanger springCup)
                    |> Expect.equal (DeleteTournament "t-1")
        ]
